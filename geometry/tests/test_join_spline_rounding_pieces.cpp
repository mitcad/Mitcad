// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// the pieces of one face an operation made on B-spline surfaces of their
// own that go on from one another along v (mitcad#4936): the geometry
// kernel made a rounding's face in two pieces, each its own approximation
// of the rolling ball's sweep, which meet along the section between them,
// where the bodies the files store have one face (a housing's rounding in
// two halves of 18.70 mm2 where the file has one face of 37.41 mm2, a
// knob's roundings in two and three pieces). Pieces of two faces stay
// apart, as do pieces whose rounding's contact passes onto another face
// at an end of the edge between them (mitcad#4542), and pieces of one face
// that is not a rounding's (a modelled thread's, mitcad#5037). Also pieces
// whose ranges of u differ (mitcad#5267: a rounding's two pieces over u 0
// to 0.791145 and 0 to 0.791148, where a later rounding runs over the end
// of a full round's half cylinder): a B-spline's knots mapped linearly
// leave its surface as it is.
//
// A quarter-round bar (the quarter disc x, z >= 0, x^2 + z^2 <= 4, drawn
// out along y from 0 to 10) sewn of faces: its round in two pieces, y in
// [0, 5] and [5, 10], each on a B-spline surface of its own (of degree 1
// along v over [0, 5], and of degree 2 over [3, 8]), which meet along the
// arc at y = 5; its floor and back each two planes, its ends quarter discs.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <ShapeFix_Solid.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kRadius = 2.0;
constexpr double kQuarterRoundArea = 15.707963267948966; // a quarter of 2 pi r times 5
constexpr double kQuarterDiscArea = 3.141592653589793;   // a quarter of pi r^2

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

GProp_GProps area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props;
}

// The round's piece from y = `y0` to `y1` on a B-spline surface of its own:
// the quarter arc from (2, y, 0) to (0, y, 2) along u (rational, degree
// 2) over u in [`u0`, `u1`], along v of `degree` (1 or 2) over v in [`v0`,
// `v0` + 5].
TopoDS_Face round_piece(double y0, double y1, int degree, double v0, double u0 = 0.0, double u1 = 1.0) {
  const double w = std::sqrt(0.5);
  const int rows = degree + 1;
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, rows);
  NCollection_Array2<double> weights(1, 3, 1, rows);
  for (int j = 1; j <= rows; ++j) {
    const double y = y0 + (y1 - y0) * (j - 1) / degree;
    poles.SetValue(1, j, gp_Pnt(kRadius, y, 0));
    poles.SetValue(2, j, gp_Pnt(kRadius, y, kRadius));
    poles.SetValue(3, j, gp_Pnt(0, y, kRadius));
    weights.SetValue(1, j, 1.0);
    weights.SetValue(2, j, w);
    weights.SetValue(3, j, 1.0);
  }
  NCollection_Array1<double> uknots(1, 2);
  NCollection_Array1<int> umults(1, 2);
  uknots.SetValue(1, u0);
  uknots.SetValue(2, u1);
  umults.SetValue(1, 3);
  umults.SetValue(2, 3);
  NCollection_Array1<double> vknots(1, 2);
  NCollection_Array1<int> vmults(1, 2);
  vknots.SetValue(1, v0);
  vknots.SetValue(2, v0 + 5.0);
  vmults.SetValue(1, rows);
  vmults.SetValue(2, rows);
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, 2, degree);
  return BRepBuilderAPI_MakeFace(surface, 1e-7).Face();
}

// A rectangle's face through four points.
TopoDS_Face rectangle(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, const gp_Pnt& d) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakePolygon(a, b, c, d, true).Wire(), true).Face();
}

// The quarter-round bar from y = 0 to 10: its round in two pieces (y in
// [0, 5] of degree 1 along v over [0, 5], y in [5, 10] of degree 2 over
// [3, 8]), its floor and its back each two planes, its ends quarter discs;
// the round's pieces named `first` and `second` (by the middle of each
// along y), the other faces B:f<k>; the second piece over u in [`u0`,
// `u1`], the first over [0, 1].
ShapePtr bar(const char* first, const char* second, double u0 = 0.0, double u1 = 1.0) {
  BRepBuilderAPI_Sewing sewing(1e-6);
  sewing.Add(round_piece(0.0, 5.0, 1, 0.0));
  sewing.Add(round_piece(5.0, 10.0, 2, 3.0, u0, u1));
  for (const double y : {0.0, 5.0}) {
    sewing.Add(rectangle(gp_Pnt(0, y, 0), gp_Pnt(kRadius, y, 0), gp_Pnt(kRadius, y + 5, 0), gp_Pnt(0, y + 5, 0)));
    sewing.Add(rectangle(gp_Pnt(0, y, 0), gp_Pnt(0, y + 5, 0), gp_Pnt(0, y + 5, kRadius), gp_Pnt(0, y, kRadius)));
  }
  for (const double y : {0.0, 10.0}) {
    const gp_Pnt o(0, y, 0);
    const gp_Pnt a(kRadius, y, 0);
    const gp_Pnt b(0, y, kRadius);
    const gp_Pnt mid(kRadius * std::sqrt(0.5), y, kRadius * std::sqrt(0.5));
    BRepBuilderAPI_MakeWire wire;
    wire.Add(BRepBuilderAPI_MakeEdge(o, a).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, mid, b).Value()).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(b, o).Edge());
    sewing.Add(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face());
  }
  sewing.Perform();
  BRepBuilderAPI_MakeSolid solid(TopoDS::Shell(sewing.SewedShape()));
  ShapeFix_Solid fix(solid.Solid());
  fix.Perform();
  const TopoDS_Shape shape = fix.Solid();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const GProp_GProps props = area_of(it.Current());
    std::string name = "B:f" + std::to_string(k++);
    if (std::abs(props.Mass() - kQuarterRoundArea) < 1e-6) {
      name = props.CentreOfMass().Y() < 5.0 ? first : second;
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The faces of `shape` of the round (by area: `area`) and how many there are.
int round_faces(const Shape& shape, double area, int* found = nullptr) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (std::abs(area_of(shape.face(i)).Mass() - area) < 1e-6) {
      ++count;
      if (found != nullptr) {
        *found = i;
      }
    }
  }
  return count;
}

// (mitcad#5396) The arcs between the faces of `shape` of the round (by
// area: `area`) and its end discs, each with the continuity it stores
// between them; with `mark`, G1 stored on each first, as a rounding stores
// it along the faces it rounds.
std::vector<GeomAbs_Shape> end_arcs(const Shape& shape, double area, bool mark) {
  std::vector<GeomAbs_Shape> out;
  BRep_Builder builder;
  for (int r = 0; r < shape.face_count(); ++r) {
    const TopoDS_Face round = TopoDS::Face(shape.face(r));
    if (std::abs(area_of(round).Mass() - area) >= 1e-6) {
      continue;
    }
    for (int d = 0; d < shape.face_count(); ++d) {
      const TopoDS_Face disc = TopoDS::Face(shape.face(d));
      if (std::abs(area_of(disc).Mass() - kQuarterDiscArea) >= 1e-6) {
        continue;
      }
      for (TopExp_Explorer a(round, TopAbs_EDGE); a.More(); a.Next()) {
        for (TopExp_Explorer b(disc, TopAbs_EDGE); b.More(); b.Next()) {
          if (!a.Current().IsSame(b.Current())) {
            continue;
          }
          const TopoDS_Edge edge = TopoDS::Edge(a.Current());
          if (mark) {
            builder.Continuity(edge, round, disc, GeomAbs_G1);
          }
          out.push_back(BRep_Tool::Continuity(edge, round, disc));
        }
      }
    }
  }
  return out;
}

void pieces_joined(double u0, double u1) {
  const ShapePtr body = bar("F9:fillet(E{F1:top|F1:side})#0", "F9:fillet(E{F1:top|F1:side})#1", u0, u1);
  CHECK(body->face_count() == 8);
  CHECK(round_faces(*body, kQuarterRoundArea) == 2);
  // (mitcad#5396) The round's arcs with the end discs stored G1, as a
  // rounding stores it along its boundary.
  CHECK(end_arcs(*body, kQuarterRoundArea, true).size() == 2);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join spline rounding pieces (the second over u %g to %g): %d faces\n", u0, u1,
              joined->face_count());
  // The round one face of both pieces' area, on one B-spline surface, with
  // both names; the floor's and the back's pieces, planes, joined as before.
  CHECK(joined->face_count() == 5);
  int round = -1;
  CHECK(round_faces(*joined, 2.0 * kQuarterRoundArea, &round) == 1);
  if (round >= 0) {
    CHECK(BRepAdaptor_Surface(joined->face(round), false).GetType() == GeomAbs_BSplineSurface);
    CHECK(joined->face_names(round).size() == 2);
  }
  // (mitcad#5396) The joined round keeps the continuity its pieces stored
  // with the end discs: the drawings read a rounding's tangent edges by it.
  const std::vector<GeomAbs_Shape> kept = end_arcs(*joined, 2.0 * kQuarterRoundArea, false);
  std::printf("join spline rounding pieces: %zu end arcs, continuities", kept.size());
  for (const GeomAbs_Shape c : kept) {
    std::printf(" %d", static_cast<int>(c));
  }
  std::printf("\n");
  CHECK(kept.size() == 2);
  for (const GeomAbs_Shape c : kept) {
    CHECK(c == GeomAbs_G1);
  }
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK(std::abs(volume_of(joined->occt()) - volume_of(body->occt())) < 1e-6 * volume_of(body->occt()));
}

void test_pieces_of_one_rounding_face_are_joined() {
  pieces_joined(0.0, 1.0);
}

// (mitcad#5267) The second piece over another range of u: a little longer,
// as the geometry kernel's pieces of one rounding came, and moved and
// twice as long. (mitcad#5334) And over [0, 3.25], as two pieces of a
// rounding of a reported design over 0..1.61 and 0..5.23.
void test_pieces_over_other_ranges_of_u_are_joined() {
  pieces_joined(0.0, 1.000004);
  pieces_joined(0.5, 2.5);
  pieces_joined(0.0, 3.25);
}

// (mitcad#5334) The area a band of pieces on one cylinder made one face
// must keep (band_area_matches): within 1e-6 of the pieces', or within a
// strip of the import's geometric tolerance along the outer edges; a face
// that covers another part of the cylinder is off by far more.
void test_band_area_within_the_strip() {
  // (The reported tube's wall: 0.016 mm2 apart, about 0.0004 %, along two
  // rims of a 13 mm cylinder and the cuts between them.)
  CHECK(detail::band_area_matches(3807.737404, 3807.753648, 2.0 * 6.283185307179586 * 13.0));
  CHECK(detail::band_area_matches(3807.753648, 3807.737404, 2.0 * 6.283185307179586 * 13.0));
  // (Within 1e-6 of the area, whatever the edges' length.)
  CHECK(detail::band_area_matches(1000.0005, 1000.0, 0.0));
  // (Past the strip: 0.01 mm along 100 mm of edges is 1 mm2.)
  CHECK(!detail::band_area_matches(1002.0, 1000.0, 100.0));
  CHECK(!detail::band_area_matches(500.0, 1000.0, 100.0));
}

// Faces of two features (not pieces of one face) stay apart.
void test_faces_of_two_features_stay_apart() {
  const ShapePtr body = bar("F9:fillet(E{F1:top|F1:side})", "F12:fillet(E{F1:top|F1:end})");
  CHECK(body->face_count() == 8);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join spline rounding pieces: two features' faces: %d faces\n", joined->face_count());
  CHECK(joined->face_count() == 6);
  CHECK(round_faces(*joined, kQuarterRoundArea) == 2);
}

// Pieces of one face that is not a rounding's (a modelled thread's faces,
// each on a piece of its screw surface of its own) stay apart: the merge
// after a cut into a threaded rod joined them (mitcad#5037). Also a thread
// cut into a rounding's face, whose names hold the rounding's name inside
// the thread's own (mitcad#5036).
void test_pieces_of_a_thread_face_stay_apart() {
  const char* const pairs[][2] = {
      {"T:thread(R:side(c1))#0", "T:thread(R:side(c1))#1"},
      {"T:thread(F9:fillet(E{F1:top|F1:side}))#0", "T:thread(F9:fillet(E{F1:top|F1:side}))#1"},
  };
  for (const auto& names : pairs) {
    const ShapePtr body = bar(names[0], names[1]);
    CHECK(body->face_count() == 8);
    const ShapePtr joined = detail::join_same_surfaces(body);
    CHECK(joined != nullptr);
    if (joined == nullptr) {
      continue;
    }
    std::printf("join spline rounding pieces: a thread's pieces (%s): %d faces\n", names[0], joined->face_count());
    CHECK(joined->face_count() == 6);
    CHECK(round_faces(*joined, kQuarterRoundArea) == 2);
  }
}

// The pieces of a rounding along two pieces of one edge (an edge an earlier
// operation left in two, a cylinder's seam crossing it; their names differ
// in the edge's piece number) are pieces of one rounding face and are
// joined (mitcad#5070: a knob's rounding in two halves of 7.26 mm2 on
// B-spline surfaces of their own where the file has one face of
// 14.52 mm2). Roundings along edges of two pieces of a face (the names
// differ in that face's piece number) stay apart.
void test_pieces_along_pieces_of_one_edge_are_joined() {
  const ShapePtr body = bar("F12:fillet(E{F11:fillet(E{F1:top|F1:side})#0|F4:side(c15)}#0)#1",
                            "F12:fillet(E{F11:fillet(E{F1:top|F1:side})#0|F4:side(c15)}#1)#1");
  CHECK(body->face_count() == 8);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined != nullptr) {
    std::printf("join spline rounding pieces: along pieces of one edge: %d faces\n", joined->face_count());
    CHECK(joined->face_count() == 5);
    int round = -1;
    CHECK(round_faces(*joined, 2.0 * kQuarterRoundArea, &round) == 1);
    if (round >= 0) {
      CHECK(joined->face_names(round).size() == 2);
    }
    CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  }
  const ShapePtr other = bar("F12:fillet(E{F11:fillet(E{F1:top|F1:side})#0|F4:side(c15)})#1",
                             "F12:fillet(E{F11:fillet(E{F1:top|F1:side})#1|F4:side(c15)})#1");
  const ShapePtr apart = detail::join_same_surfaces(other);
  CHECK(apart != nullptr);
  if (apart != nullptr) {
    std::printf("join spline rounding pieces: along edges of two faces' pieces: %d faces\n", apart->face_count());
    CHECK(apart->face_count() == 6);
    CHECK(round_faces(*apart, kQuarterRoundArea) == 2);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_spline_rounding_pieces) {
  test::guarded("pieces_along_pieces_of_one_edge_are_joined", test_pieces_along_pieces_of_one_edge_are_joined);
  test::guarded("pieces_of_one_rounding_face_are_joined", test_pieces_of_one_rounding_face_are_joined);
  test::guarded("pieces_over_other_ranges_of_u_are_joined", test_pieces_over_other_ranges_of_u_are_joined);
  test::guarded("band_area_within_the_strip", test_band_area_within_the_strip);
  test::guarded("faces_of_two_features_stay_apart", test_faces_of_two_features_stay_apart);
  test::guarded("pieces_of_a_thread_face_stay_apart", test_pieces_of_a_thread_face_stay_apart);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("pieces of one rounding face on B-spline surfaces of their own are joined: ok\n");
  return 0;
}
