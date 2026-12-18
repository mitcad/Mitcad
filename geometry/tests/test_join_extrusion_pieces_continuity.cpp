// SPDX-License-Identifier: MIT
// The pieces of an extruded spline's side, joined onto the extrusion of
// their curves joined into one (on_joined_extrusion, mitcad#2930), keep the
// continuities their edges store with the sides beside them (mitcad#5401,
// as the pieces of a rounding on a joined B-spline surface do since
// mitcad#5396): an edge keys its continuities by the faces' surfaces, and
// a piece moved onto the joined surface left its edges with none for it,
// so a smooth edge of the joined side was taken for a sharp one (the
// drawings then find such an edge anew by their own test).
//
// The profile: a cubic top from (0, 0) to (100, 0) bulging up, going on
// tangentially at each end into a straight line down to y = -25, and a
// bottom line between those; the top split at its parameter 0.4 into two
// pieces with the curve's own parameters (as a sketch's pieces of one
// curve are), the profile drawn out 15 mm along z. The upright edges where
// the top's pieces go on into the lines' planes store G1 before the join;
// after it the top's one side keeps G1 with both planes.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kHeight = 15.0;
// Where the top is split, on the curve's parameter (0 to 1).
constexpr double kSplit = 0.4;

GProp_GProps area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The top: a cubic from (0, 0) to (100, 0) bulging up, starting along
// (30, 25) and ending along (30, -25).
occ::handle<Geom_BSplineCurve> top_curve() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles.SetValue(1, gp_Pnt(0.0, 0.0, 0.0));
  poles.SetValue(2, gp_Pnt(30.0, 25.0, 0.0));
  poles.SetValue(3, gp_Pnt(70.0, 25.0, 0.0));
  poles.SetValue(4, gp_Pnt(100.0, 0.0, 0.0));
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  return new Geom_BSplineCurve(poles, knots, multiplicities, 3);
}

// The top's piece from `from` to `to`, its parameters the curve's own.
TopoDS_Edge top_piece(double from, double to) {
  const occ::handle<Geom_BSplineCurve> piece = occ::down_cast<Geom_BSplineCurve>(top_curve()->Copy());
  piece->Segment(from, to);
  return BRepBuilderAPI_MakeEdge(piece).Edge();
}

TopoDS_Edge line(const gp_Pnt& a, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
}

bool is_plane(const TopoDS_Face& face) {
  return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane;
}

// A plane across the extrusion (its start or its end).
bool is_cap(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  return surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1.0e-9);
}

// An edge running up the extrusion (its ends at two heights).
bool upright(const TopoDS_Edge& edge) {
  TopoDS_Vertex v0;
  TopoDS_Vertex v1;
  TopExp::Vertices(edge, v0, v1);
  return std::abs(BRep_Tool::Pnt(v0).Z() - BRep_Tool::Pnt(v1).Z()) > 1.0e-6;
}

// The profile with its top in two pieces, drawn out along z, its faces
// named as an extrusion F2 names them (the top's pieces as pieces of the
// sketch's curve c1).
ShapePtr prism() {
  const gp_Pnt start(0.0, 0.0, 0.0);
  const gp_Pnt end(100.0, 0.0, 0.0);
  const gp_Pnt left(-30.0, -25.0, 0.0);
  const gp_Pnt right(130.0, -25.0, 0.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(line(left, start));
  wire.Add(top_piece(0.0, kSplit));
  wire.Add(top_piece(kSplit, 1.0));
  wire.Add(line(end, right));
  wire.Add(line(right, left));
  CHECK(wire.IsDone());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape shape = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 0.0, kHeight)).Shape();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  const double split_x = top_curve()->Value(kSplit).X();
  std::vector<Shape::NamedFace> names;
  int k = 2;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const gp_Pnt centre = area_of(face).CentreOfMass();
    std::string name;
    if (is_cap(face)) {
      name = centre.Z() < 0.5 * kHeight ? "F2:start" : "F2:end";
    } else if (!is_plane(face)) {
      name = centre.X() < split_x ? "F2:side(c1[c4,c5])" : "F2:side(c1[c5,c2])";
    } else {
      name = "F2:side(c" + std::to_string(k++) + ")";
    }
    names.push_back({face, {name}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The upright edges between the faces of `shape` along the top (not
// planes) and the planes beside them, each with the continuity it stores
// between the two; with `mark`, G1 stored on each first (the top goes on
// tangentially into the lines there).
std::vector<GeomAbs_Shape> smooth_edges(const Shape& shape, bool mark) {
  std::vector<GeomAbs_Shape> out;
  BRep_Builder builder;
  for (int s = 0; s < shape.face_count(); ++s) {
    const TopoDS_Face side = TopoDS::Face(shape.face(s));
    if (is_plane(side)) {
      continue;
    }
    for (int p = 0; p < shape.face_count(); ++p) {
      const TopoDS_Face plane = TopoDS::Face(shape.face(p));
      if (!is_plane(plane) || is_cap(plane)) {
        continue;
      }
      for (TopExp_Explorer a(side, TopAbs_EDGE); a.More(); a.Next()) {
        for (TopExp_Explorer b(plane, TopAbs_EDGE); b.More(); b.Next()) {
          if (!a.Current().IsSame(b.Current()) || !upright(TopoDS::Edge(a.Current()))) {
            continue;
          }
          const TopoDS_Edge edge = TopoDS::Edge(a.Current());
          if (mark) {
            builder.Continuity(edge, side, plane, GeomAbs_G1);
          }
          out.push_back(BRep_Tool::Continuity(edge, side, plane));
        }
      }
    }
  }
  return out;
}

int curved_faces(const Shape& shape) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    count += is_plane(TopoDS::Face(shape.face(i))) ? 0 : 1;
  }
  return count;
}

void test_joined_side_keeps_g1_with_the_planes_beside_it() {
  const ShapePtr body = prism();
  // The top's two pieces, three planes along the lines, start and end.
  CHECK(body->face_count() == 7);
  CHECK(curved_faces(*body) == 2);
  // (Each piece's upright edge with the line's plane it goes on into.)
  CHECK(smooth_edges(*body, true).size() == 2);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join extrusion pieces continuity: %d faces, %d along the top\n", joined->face_count(),
              curved_faces(*joined));
  CHECK(joined->face_count() == 6);
  CHECK(curved_faces(*joined) == 1);
  for (int i = 0; i < joined->face_count(); ++i) {
    if (!is_plane(TopoDS::Face(joined->face(i)))) {
      CHECK(BRepAdaptor_Surface(joined->face(i), false).GetType() == GeomAbs_SurfaceOfExtrusion);
      CHECK(joined->face_names(i).size() == 2);
    }
  }
  // (mitcad#5401) The joined side keeps the G1 its pieces stored with the
  // planes beside it.
  const std::vector<GeomAbs_Shape> kept = smooth_edges(*joined, false);
  std::printf("join extrusion pieces continuity: %zu smooth edges, continuities", kept.size());
  for (const GeomAbs_Shape c : kept) {
    std::printf(" %d", static_cast<int>(c));
  }
  std::printf("\n");
  CHECK(kept.size() == 2);
  for (const GeomAbs_Shape c : kept) {
    CHECK(c == GeomAbs_G1);
  }
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  // (Within 1e-3: OCCT's fixed integration points do not stop at the
  // joined curve's knot inside the face, as test_spline_side_join.cpp
  // says.)
  CHECK(std::abs(volume_of(joined->occt()) - volume_of(body->occt())) < 1.0e-3 * volume_of(body->occt()));
}

} // namespace

MITCAD_BUNDLED_TEST(join_extrusion_pieces_continuity) {
  test::guarded("joined_side_keeps_g1_with_the_planes_beside_it", test_joined_side_keeps_g1_with_the_planes_beside_it);
  return test::failures == 0 ? 0 : 1;
}
