// SPDX-License-Identifier: MIT
// Port patch 2713: the end of a rounding that takes a face at the end
// narrower than the ball away whole, ended on the faces beyond that face,
// grown up to it (mitcad#2713), and in general (mitcad#2726: several faces
// beyond, faces beyond meeting neither face the rounding rolls on, variable
// roundings; the tests after test_four_at_once).
//
// A block 30 x 8 x 40 (y up, from -4 to 4) with a recess from its top down
// to y = 1, its floor x 5..25, its sides sloped 45 degrees (x 2..28 at the
// top), its end walls at z = 5 and z = 35; under it a pocket of the floor's
// size, down to y = -2, its vertical corners rounded with 2. The pocket's
// corners are tangent to the slopes' feet and to the end walls, so that the
// recess floor is left only as four curvilinear triangles 2 across. The
// concave edges between the end walls and the slopes rounded with 3: at its
// low end each rounding takes its triangle away, and the pocket's corner
// cylinder and side wall grow up to meet it (as a reported design's eight
// such corners are stored).
//
// Without the patch OCCT computes the rounding's end section past the
// vertex, finds no face at the end there and cuts it with the faces round
// the vertex: an invalid solid for one corner and for the four. With it the
// rounding is cut by the corner cylinder's surface and the wall's, the edge
// between the end wall and the corner cylinder and the edge between the
// corner cylinder and the wall prolonged up to it:
// - the end wall's contact meets that first edge's line (x = 7 at the
//   corner at x = 5, the corner cylinder's centre 2 in from both) where
//   (x - 5) + (y - 1) = 3 sqrt 2, at y = 1 + 3 sqrt 2 - 2: the corner
//   cylinder grows up to there;
// - the rounding's cylinder (radius 3, its axis 3 from the end wall and
//   from the slope, x + y = 6 + 3 sqrt 2 and z = 8) meets the wall x = 5 at
//   z = 7 where 1 + ((y - 1 - 3 sqrt 2) / sqrt 2)^2 = 9, at
//   y = 3 sqrt 2 - 3: the wall grows up to there.
// The face count stays (each rounding adds a face and takes the triangle
// away), the four corners add the same volume, and the four at once four
// times that.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

const double kS2 = std::sqrt(2.0);

// The block with the recess and the pocket (one solid, the coplanar faces
// of the recess and the pocket merged as a modeller stores them); null when
// a step fails.
TopoDS_Shape recess_over_pocket() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, -4, 0), 30, 8, 40).Shape();
  BRepBuilderAPI_MakePolygon section(gp_Pnt(5, 1, 5), gp_Pnt(25, 1, 5), gp_Pnt(29, 5, 5), gp_Pnt(1, 5, 5), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  const TopoDS_Shape recess = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 30)).Shape();
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(5, -2, 5), 20, 3, 30).Shape();
  const std::vector<TopoDS_Edge> verticals = port::edges_where(box, [](const gp_Pnt& p) {
    return std::abs(p.Y() + 0.5) < 1e-9 && (std::abs(p.X() - 5) < 1e-9 || std::abs(p.X() - 25) < 1e-9);
  });
  CHECK(verticals.size() == 4);
  const TopoDS_Shape pocket = port::rounded(box, verticals, 2.0);
  CHECK(!pocket.IsNull());
  if (pocket.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut first(block, recess);
  CHECK(first.IsDone());
  if (!first.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut second(first.Shape(), pocket);
  CHECK(second.IsDone());
  if (!second.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(second.Shape(), true, true, false);
  unify.Build();
  TopExp_Explorer solids(unify.Shape(), TopAbs_SOLID);
  CHECK(solids.More());
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The four concave edges between the end walls and the slopes.
std::vector<TopoDS_Edge> corner_edges(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 2.5) < 1e-9 && (std::abs(p.Z() - 5) < 1e-9 || std::abs(p.Z() - 35) < 1e-9)
           && (std::abs(p.X() - 3.5) < 1e-9 || std::abs(p.X() - 26.5) < 1e-9);
  });
}

// The highest point of the faces of a kind (the pocket's corner cylinders
// of radius 2, or the pocket's side wall x = 5) within a box about the
// corner at (5, 1, 5).
double top_of(const TopoDS_Shape& shape, bool cylinder) {
  double top = -1e100;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&  face = TopoDS::Face(f.Current());
    BRepAdaptor_Surface s(face);
    bool                kind = false;
    if (cylinder) {
      kind = s.GetType() == GeomAbs_Cylinder && std::abs(s.Cylinder().Radius() - 2.0) < 1e-9
             && std::abs(s.Cylinder().Location().X() - 7.0) < 1e-9 && std::abs(s.Cylinder().Location().Z() - 7.0) < 1e-9;
    } else {
      kind = s.GetType() == GeomAbs_Plane && std::abs(std::abs(s.Plane().Axis().Direction().X()) - 1.0) < 1e-9
             && std::abs(s.Plane().Location().X() - 5.0) < 1e-9;
    }
    if (!kind) {
      continue;
    }
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      if (p.X() < 8.0 && p.Z() < 8.0) {
        top = std::max(top, p.Y());
      }
    }
  }
  return top;
}

void test_each_corner_alone() {
  const TopoDS_Shape body = recess_over_pocket();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const int                      faces  = port::count_of(body, TopAbs_FACE);
  const std::vector<TopoDS_Edge> edges  = corner_edges(body);
  CHECK(edges.size() == 4);
  double first = 0.0;
  for (const TopoDS_Edge& edge : edges) {
    const TopoDS_Shape shape = port::rounded(body, {edge}, 3.0);
    CHECK(port::valid(shape));
    if (shape.IsNull()) {
      continue;
    }
    // One face more (the rounding), one less (the floor's triangle).
    CHECK(port::count_of(shape, TopAbs_FACE) == faces);
    const double added = port::volume_of(shape) - before;
    std::printf("p2713: one corner adds %.9f\n", added);
    CHECK(added > 0.0);
    if (first == 0.0) {
      first = added;
    } else {
      CHECK_NEAR_TOL(added, first, 1e-7);
    }
  }
  // The corner at (5, 1, 5): the corner cylinder and the wall grown up to
  // the rounding.
  const std::vector<TopoDS_Edge> at = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X() - 3.5) < 1e-9 && std::abs(p.Y() - 2.5) < 1e-9 && std::abs(p.Z() - 5) < 1e-9;
  });
  CHECK(at.size() == 1);
  const TopoDS_Shape shape = at.size() == 1 ? port::rounded(body, at, 3.0) : TopoDS_Shape();
  if (!shape.IsNull()) {
    CHECK(std::abs(top_of(shape, true) - (1.0 + 3.0 * kS2 - 2.0)) < 1e-6);
    CHECK(std::abs(top_of(shape, false) - (3.0 * kS2 - 3.0)) < 1e-6);
  }
}

void test_four_at_once() {
  const TopoDS_Shape body = recess_over_pocket();
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges  = corner_edges(body);
  CHECK(edges.size() == 4);
  const TopoDS_Shape one = port::rounded(body, {edges.front()}, 3.0);
  const TopoDS_Shape all = port::rounded(body, edges, 3.0);
  CHECK(port::valid(all));
  if (one.IsNull() || all.IsNull()) {
    return;
  }
  CHECK(port::count_of(all, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  CHECK_NEAR_TOL(port::volume_of(all) - before, 4.0 * (port::volume_of(one) - before), 1e-7);
}

// mitcad#2726: the kinds the first version left to the old intersection at
// the end: two faces beyond the face at the end, a face beyond meeting
// neither face the rounding rolls on, and a variable rounding.

// The block less a recess and a pocket, merged; null when a step fails.
TopoDS_Shape block_less(const TopoDS_Shape& recess, const TopoDS_Shape& pocket) {
  if (recess.IsNull() || pocket.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, -4, 0), 30, 8, 40).Shape();
  BRepAlgoAPI_Cut    first(block, recess);
  CHECK(first.IsDone());
  if (!first.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut second(first.Shape(), pocket);
  CHECK(second.IsDone());
  if (!second.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(second.Shape(), true, true, false);
  unify.Build();
  TopExp_Explorer solids(unify.Shape(), TopAbs_SOLID);
  CHECK(solids.More());
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// A prism of a closed polygon.
TopoDS_Shape prism_of(const std::vector<gp_Pnt>& points, const gp_Vec& along) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : points) {
    polygon.Add(p);
  }
  polygon.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, along).Shape();
}

// The recess with its sides sloped 45 degrees and its end walls upright.
TopoDS_Shape recess_upright_ends() {
  return prism_of({gp_Pnt(5, 1, 5), gp_Pnt(25, 1, 5), gp_Pnt(29, 5, 5), gp_Pnt(1, 5, 5)}, gp_Vec(0, 0, 30));
}

// The recess with all four sides sloped 45 degrees, the same floor.
TopoDS_Shape recess_sloped_all_round() {
  const TopoDS_Shape across =
    prism_of({gp_Pnt(5, 1, 0), gp_Pnt(25, 1, 0), gp_Pnt(29, 5, 0), gp_Pnt(1, 5, 0)}, gp_Vec(0, 0, 40));
  const TopoDS_Shape along =
    prism_of({gp_Pnt(0, 1, 5), gp_Pnt(0, 1, 35), gp_Pnt(0, 5, 39), gp_Pnt(0, 5, 1)}, gp_Vec(30, 0, 0));
  BRepAlgoAPI_Common common(across, along);
  CHECK(common.IsDone());
  return common.IsDone() ? common.Shape() : TopoDS_Shape();
}

// The pocket of the floor's size, its vertical corners rounded with r.
TopoDS_Shape pocket_rounded(double r) {
  const TopoDS_Shape             box       = BRepPrimAPI_MakeBox(gp_Pnt(5, -2, 5), 20, 3, 30).Shape();
  const std::vector<TopoDS_Edge> verticals = port::edges_where(box, [](const gp_Pnt& p) {
    return std::abs(p.Y() + 0.5) < 1e-9 && (std::abs(p.X() - 5) < 1e-9 || std::abs(p.X() - 25) < 1e-9);
  });
  CHECK(verticals.size() == 4);
  const TopoDS_Shape pocket = port::rounded(box, verticals, r);
  CHECK(!pocket.IsNull());
  return pocket;
}

// The pocket of the floor's size, each vertical corner cut by two facets:
// the chords of the radius r arc through the arc's middle.
TopoDS_Shape pocket_faceted(double r) {
  const double m = r * (1.0 - 1.0 / kS2);
  const double p = 5 + r, q = 25 - r, t = 35 - r, a = 5 + m, b = 25 - m, c = 35 - m;
  return prism_of({gp_Pnt(p, -2, 5), gp_Pnt(q, -2, 5), gp_Pnt(b, -2, a), gp_Pnt(25, -2, p), gp_Pnt(25, -2, t),
                   gp_Pnt(b, -2, c), gp_Pnt(q, -2, 35), gp_Pnt(p, -2, 35), gp_Pnt(a, -2, c), gp_Pnt(5, -2, t),
                   gp_Pnt(5, -2, p), gp_Pnt(a, -2, a)},
                  gp_Vec(0, 3, 0));
}

// The four concave edges at the recess's corners, their middles at
// y = 2.5, x = 3.5 or 26.5 and z = z0 or 40 - z0; the one at x = 3.5,
// z = z0 (from the corner at (5, 1, 5)) first.
std::vector<TopoDS_Edge> corners_at(const TopoDS_Shape& body, double z0) {
  std::vector<TopoDS_Edge> edges = port::edges_where(body, [z0](const gp_Pnt& p) {
    return std::abs(p.Y() - 2.5) < 1e-9 && (std::abs(p.Z() - z0) < 1e-9 || std::abs(p.Z() - (40 - z0)) < 1e-9)
           && (std::abs(p.X() - 3.5) < 1e-9 || std::abs(p.X() - 26.5) < 1e-9);
  });
  const auto first = std::find_if(edges.begin(), edges.end(), [z0](const TopoDS_Edge& e) {
    double                        f = 0.0, l = 0.0;
    const occ::handle<Geom_Curve> c = BRep_Tool::Curve(e, f, l);
    const gp_Pnt                  p = c->Value(0.5 * (f + l));
    return std::abs(p.X() - 3.5) < 1e-9 && std::abs(p.Z() - z0) < 1e-9;
  });
  if (first != edges.end()) {
    std::iter_swap(edges.begin(), first);
  }
  return edges;
}

// The edges rounded with a variable radius, 3 at their ends and 2.6 at
// their middles; a null shape when it fails.
TopoDS_Shape rounded_variable(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeFillet     fillet(body);
  NCollection_Array1<gp_Pnt2d> law(1, 3);
  law(1) = gp_Pnt2d(0.0, 3.0);
  law(2) = gp_Pnt2d(0.5, 2.6);
  law(3) = gp_Pnt2d(1.0, 3.0);
  for (const TopoDS_Edge& edge : edges) {
    fillet.Add(law, edge);
  }
  return port::built(fillet, "variable fillet");
}

// The highest vertex of a shape on the vertical line through (x, z).
double top_at(const TopoDS_Shape& shape, double x, double z) {
  double top = -1e100;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    if (std::abs(p.X() - x) < 1e-6 && std::abs(p.Z() - z) < 1e-6) {
      top = std::max(top, p.Y());
    }
  }
  return top;
}

// Whether a shape has a vertex at p.
bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-6) {
      return true;
    }
  }
  return false;
}

// Rounds each corner alone and the four at once: each valid with the
// body's faces (the rounding one more, the floor's triangle one less), the
// corners adding the same volume within `same`, the four at once four times
// one corner's within `same`. The first corner's result in `first`.
void corners_alone_and_at_once(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges,
                               const std::function<TopoDS_Shape(const std::vector<TopoDS_Edge>&)>& round,
                               double same, TopoDS_Shape& first) {
  CHECK(port::valid(body));
  CHECK(edges.size() == 4);
  if (body.IsNull() || edges.size() != 4) {
    return;
  }
  const double before = port::volume_of(body);
  const int    faces  = port::count_of(body, TopAbs_FACE);
  double       one    = 0.0;
  for (const TopoDS_Edge& edge : edges) {
    const TopoDS_Shape shape = round({edge});
    CHECK(port::valid(shape));
    if (shape.IsNull()) {
      continue;
    }
    CHECK(port::count_of(shape, TopAbs_FACE) == faces);
    const double added = port::volume_of(shape) - before;
    std::printf("p2713 (%s): one corner adds %.9f\n", what, added);
    CHECK(added > 0.0);
    if (first.IsNull()) {
      first = shape;
      one   = added;
    } else {
      CHECK_NEAR_TOL(added, one, same);
    }
  }
  const TopoDS_Shape all = round(edges);
  CHECK(port::valid(all));
  if (all.IsNull()) {
    return;
  }
  CHECK(port::count_of(all, TopAbs_FACE) == faces);
  const double added = port::volume_of(all) - before;
  std::printf("p2713 (%s): the four add %.9f\n", what, added);
  CHECK_NEAR_TOL(added, 4.0 * one, same);
}

// Two faces beyond the floor's triangle: the pocket's corners cut by two
// facets each. Without the extension the old intersection at the end gives
// an invalid solid of two shells for one corner and fails for the four.
// With it the rounding is cut by both facets and the wall below the slope,
// and the edges between the end wall, the facets and the wall grow up to
// it: on the vertical line through each edge where it meets the rounding's
// cylinder (radius 3, its axis z = 8, x + y = 6 + 3 sqrt 2), at
// y = 6 + 3 sqrt 2 - x - sqrt 2 sqrt(9 - (z - 8)^2), at the end wall's
// edge (x = 7, z = 5) the cylinder's contact line.
void test_two_faces_beyond() {
  const TopoDS_Shape body = block_less(recess_upright_ends(), pocket_faceted(2.0));
  TopoDS_Shape       first;
  corners_alone_and_at_once("facets", body, corners_at(body, 5.0),
                            [&body](const std::vector<TopoDS_Edge>& e) { return port::rounded(body, e, 3.0); }, 1e-7,
                            first);
  if (first.IsNull()) {
    return;
  }
  const auto on_cylinder = [](double x, double z) {
    return 6.0 + 3.0 * kS2 - x - kS2 * std::sqrt(std::max(0.0, 9.0 - (z - 8.0) * (z - 8.0)));
  };
  CHECK(std::abs(top_at(first, 7.0, 5.0) - (3.0 * kS2 - 1.0)) < 1e-6);
  CHECK(std::abs(top_at(first, 7.0 - kS2, 7.0 - kS2) - on_cylinder(7.0 - kS2, 7.0 - kS2)) < 1e-6);
  CHECK(std::abs(top_at(first, 5.0, 7.0) - (3.0 * kS2 - 3.0)) < 1e-6);
}

// Faces beyond meeting neither face the rounding rolls on: all four sides
// of the recess sloped, the pocket's corners rounded with 1.5 or cut by two
// facets (the chords of that arc), small enough that the rounding takes the
// floor's triangle away whole. Both contacts leave their slopes across the
// slopes' feet into the pocket's walls, and the faces beyond the triangle
// meet only those walls and each other. Without the extension the end is
// cut by the faces round the vertex: the corner cylinder comes out right
// that way, the facets give an invalid solid. With it the rounding is cut
// by the end wall below the end slope, the faces beyond and the side wall,
// the edges between them grown up to the rounding's cylinder (radius 3
// about the axis through (0, 6 + 3 sqrt 2, 0) along (1, -1, 1)), and the
// slopes' feet kept from the contacts, at 5 + 3 / sqrt 2 from the corner,
// on.
void test_faces_beyond_meeting_neither() {
  // The lower of the vertical line's two points on the rounding's cylinder:
  // with u = y - k (k = 6 + 3 sqrt 2) and s = x + z,
  // 2 u^2 + 2 s u + 3 x^2 + 3 z^2 - s^2 - 27 = 0.
  const auto on_cylinder = [](double x, double z) {
    const double k = 6.0 + 3.0 * kS2, s = x + z;
    const double c = 3.0 * x * x + 3.0 * z * z - s * s - 27.0;
    return k + (-2.0 * s - std::sqrt(4.0 * s * s - 8.0 * c)) / 4.0;
  };
  const double m = 6.5 - 1.5 / kS2; // the arc's middle, x = z
  for (const bool faceted : {false, true}) {
    const TopoDS_Shape body = block_less(recess_sloped_all_round(), faceted ? pocket_faceted(1.5) : pocket_rounded(1.5));
    TopoDS_Shape       first;
    corners_alone_and_at_once(faceted ? "slopes, facets" : "slopes", body, corners_at(body, 3.5),
                              [&body](const std::vector<TopoDS_Edge>& e) { return port::rounded(body, e, 3.0); },
                              1e-7, first);
    if (first.IsNull()) {
      continue;
    }
    CHECK(std::abs(top_at(first, 6.5, 5.0) - on_cylinder(6.5, 5.0)) < 1e-6);
    CHECK(std::abs(top_at(first, 5.0, 6.5) - on_cylinder(5.0, 6.5)) < 1e-6);
    if (faceted) {
      CHECK(std::abs(top_at(first, m, m) - on_cylinder(m, m)) < 1e-6);
    }
    CHECK(has_vertex_at(first, gp_Pnt(5.0 + 3.0 / kS2, 1.0, 5.0)));
    CHECK(has_vertex_at(first, gp_Pnt(5.0, 1.0, 5.0 + 3.0 / kS2)));
  }
}

// A variable rounding: 2713's block, the corner edges rounded 3 at their
// ends and 2.6 at their middles. Without the extension the end gives an
// invalid solid; with it the corner cylinder and the wall grow up to the
// rounding, lower than a rounding of 3 (smaller towards the middle) would
// reach.
void test_variable_rounding() {
  const TopoDS_Shape body = recess_over_pocket();
  TopoDS_Shape       first;
  corners_alone_and_at_once("variable", body, corners_at(body, 5.0),
                            [&body](const std::vector<TopoDS_Edge>& e) { return rounded_variable(body, e); }, 1e-6,
                            first);
  if (first.IsNull()) {
    return;
  }
  const double cylinder = top_at(first, 7.0, 5.0), wall = top_at(first, 5.0, 7.0);
  std::printf("p2713 (variable): the corner cylinder grows to %.9f, the wall to %.9f\n", cylinder, wall);
  CHECK(cylinder > 1.0 + 1e-3 && cylinder < 3.0 * kS2 - 1.0);
  CHECK(wall > 1.0 + 1e-3 && wall < 3.0 * kS2 - 3.0);
}

} // namespace

MITCAD_PORT_TEST("2713", test_each_corner_alone);
MITCAD_PORT_TEST("2713", test_four_at_once);
MITCAD_PORT_TEST("2713", test_two_faces_beyond);
MITCAD_PORT_TEST("2713", test_faces_beyond_meeting_neither);
MITCAD_PORT_TEST("2713", test_variable_rounding);
