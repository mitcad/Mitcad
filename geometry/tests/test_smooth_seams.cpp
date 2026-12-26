// SPDX-License-Identifier: MIT
// Edges inside one smooth surface (mitcad#1773, smooth_seams.hpp): the
// views leave them out, every other edge stays.
//
// - A box: none of its 12 edges.
// - A cylinder: its seam, not its two circles. A sphere: its seam, not its
//   degenerated poles.
// - A box with a round hole through it: the hole's seam only.
// - A plate whose four upright edges are rounded: none of its 24 edges
//   (the roundings' boundaries meet the sides tangentially, on other
//   surfaces).
// - A teardrop (one closed B-spline with a sharp tip) extruded: none, its
//   seam is the crease at the tip. A closed smooth (periodic) spline and a
//   circle extruded: the seam.
// - Two faces on one plane sharing an edge: that edge; on two planes at
//   the same place: none.
// - Two boxes side by side fused (coplanar faces left on their own
//   planes): none without names; their top faces named as two pieces of
//   one face: the edge between them; named as two faces: none. Named as
//   the pieces of a mirrored copy (`F4:inst1(F1:top#0)`): the edge too.
// - unsplit_face_name drops the piece numbers wherever they stand.
//
// Pieces on different analytic surfaces (mitcad#2148):
// - A circle piped along a line and a tangent arc: its side in two pieces,
//   a cylinder and a torus; the circle between them is drawn, their two
//   seams are not (3 of 5 edges drawn). Along a line, an arc and a line:
//   both circles between the pieces (4 of 7). Along two arcs of one
//   circle: one torus, no line between its pieces (2 of 5). Along two
//   collinear lines: one cylinder (2 drawn).
// - The line-and-arc pipe mirrored, its faces named as a mirror's copy
//   (`F4:inst1(F2:side0#1)`): the same edges as the original.
// - different_analytic_surfaces: planes, cylinders, cones, spheres and
//   tori stored with other reference frames, their axes the other way or
//   their sizes off by noise below the tolerance are one surface; other
//   values or types are different; a B-spline is never judged.
// - smooth_surface_groups: the faces model_render takes as one surface.
//
// Pieces where one or both are free-form (mitcad#5959,
// different_piece_surfaces): a circle piped along a line, a tangent spline
// and a line, along a spline and a tangent arc, and along two tangent
// splines of different curvature: every circle between the pieces is
// drawn. A wavy B-spline patch cut in two, each piece on its own segment
// of it: the cut stays hidden (one surface); a flat patch and one curving
// up from it tangentially: their edge is drawn.
//
// A face without a surface (mitcad#3047): a cylinder whose side lost its
// surface, its edges' p-curves stored on none: its seam and rims are not
// smooth (drawn), without OCCT's continuity test, which crashed on it; a
// whole cylinder beside it keeps its seam hidden, a box its edges.

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <set>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Ax3.hxx>
#include <gp_Trsf.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_TFace.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>

#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/smooth_seams.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::ShapeMap;
using mitcad::geometry::smooth_seams;

int edge_count(const TopoDS_Shape& shape) {
  ShapeMap edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  return edges.Extent();
}

// A face extruded 10 mm up from a closed wire in the XY plane.
TopoDS_Shape extruded(const TopoDS_Edge& closed) {
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(closed).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 10.0)).Shape();
}

void test_box() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(20.0, 20.0, 10.0).Shape();
  CHECK(edge_count(box) == 12);
  CHECK(smooth_seams(box).Extent() == 0);
}

void test_cylinder_and_sphere() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape();
  CHECK(edge_count(cylinder) == 3);
  const ShapeMap seams = smooth_seams(cylinder);
  CHECK(seams.Extent() == 1);
  if (seams.Extent() == 1) {
    // The seam runs up the side, not round it.
    const BRepAdaptor_Curve curve(TopoDS::Edge(seams(1)));
    CHECK(curve.GetType() == GeomAbs_Line);
  }
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(5.0).Shape();
  const ShapeMap meridian = smooth_seams(sphere);
  CHECK(meridian.Extent() == 1);
  if (meridian.Extent() == 1) {
    CHECK(!BRep_Tool::Degenerated(TopoDS::Edge(meridian(1))));
  }
}

void test_hole() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(20.0, 20.0, 10.0).Shape();
  const TopoDS_Shape tool =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, 10.0, -1.0), gp::DZ()), 3.0, 12.0).Shape();
  const TopoDS_Shape holed = BRepAlgoAPI_Cut(box, tool).Shape();
  CHECK(edge_count(holed) == 15);
  CHECK(smooth_seams(holed).Extent() == 1);
}

void test_filleted_plate() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(60.0, 40.0, 5.0).Shape();
  BRepFilletAPI_MakeFillet fillet(plate);
  ShapeMap edges;
  TopExp::MapShapes(plate, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges(i)));
    if (curve.GetType() == GeomAbs_Line && curve.Line().Direction().IsParallel(gp::DZ(), 1e-9)) {
      fillet.Add(4.0, TopoDS::Edge(edges(i)));
    }
  }
  fillet.Build();
  CHECK(fillet.IsDone());
  if (!fillet.IsDone()) {
    return;
  }
  const TopoDS_Shape rounded = fillet.Shape();
  CHECK(edge_count(rounded) == 24);
  CHECK(smooth_seams(rounded).Extent() == 0);
}

void test_teardrop_and_smooth_profiles() {
  // A clamped cubic whose first and last poles are one point: closed, with
  // a sharp tip there.
  NCollection_Array1<gp_Pnt> poles(1, 5);
  poles(1) = gp_Pnt(0.0, 0.0, 0.0);
  poles(2) = gp_Pnt(20.0, 15.0, 0.0);
  poles(3) = gp_Pnt(40.0, 0.0, 0.0);
  poles(4) = gp_Pnt(20.0, -15.0, 0.0);
  poles(5) = gp_Pnt(0.0, 0.0, 0.0);
  NCollection_Array1<double> knots(1, 3);
  knots(1) = 0.0;
  knots(2) = 0.5;
  knots(3) = 1.0;
  NCollection_Array1<int> multiplicities(1, 3);
  multiplicities(1) = 4;
  multiplicities(2) = 1;
  multiplicities(3) = 4;
  const occ::handle<Geom_BSplineCurve> tip = new Geom_BSplineCurve(poles, knots, multiplicities, 3);
  const TopoDS_Shape teardrop = extruded(BRepBuilderAPI_MakeEdge(tip).Edge());
  CHECK(edge_count(teardrop) == 3);
  CHECK(smooth_seams(teardrop).Extent() == 0);

  // A periodic cubic through four points: smooth where it closes.
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 4);
  points->SetValue(1, gp_Pnt(0.0, 0.0, 0.0));
  points->SetValue(2, gp_Pnt(20.0, 12.0, 0.0));
  points->SetValue(3, gp_Pnt(40.0, 0.0, 0.0));
  points->SetValue(4, gp_Pnt(20.0, -12.0, 0.0));
  GeomAPI_Interpolate interpolate(points, true, 1e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (interpolate.IsDone()) {
    const TopoDS_Shape smooth = extruded(BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge());
    CHECK(edge_count(smooth) == 3);
    CHECK(smooth_seams(smooth).Extent() == 1);
  }

  const TopoDS_Shape round =
      extruded(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp::Origin(), gp::DZ()), 5.0)).Edge());
  CHECK(edge_count(round) == 3);
  CHECK(smooth_seams(round).Extent() == 1);
}

void test_one_plane() {
  // Vertices first, so that the edges share them and the wires take the
  // edges as they are (the shared edge one edge of both faces).
  const auto vertex = [](double x, double y) { return BRepBuilderAPI_MakeVertex(gp_Pnt(x, y, 0.0)).Vertex(); };
  const TopoDS_Vertex a = vertex(0.0, 0.0);
  const TopoDS_Vertex b = vertex(10.0, 0.0);
  const TopoDS_Vertex c = vertex(10.0, 10.0);
  const TopoDS_Vertex d = vertex(0.0, 10.0);
  const TopoDS_Vertex e = vertex(20.0, 0.0);
  const TopoDS_Vertex f = vertex(20.0, 10.0);
  const auto edge = [](const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
    return BRepBuilderAPI_MakeEdge(from, to).Edge();
  };
  const TopoDS_Edge shared = edge(b, c);
  const TopoDS_Wire left = BRepBuilderAPI_MakeWire(edge(a, b), shared, edge(c, d), edge(d, a)).Wire();
  const TopoDS_Wire right =
      BRepBuilderAPI_MakeWire(edge(b, e), edge(e, f), edge(f, c), TopoDS::Edge(shared.Reversed())).Wire();
  const occ::handle<Geom_Plane> plane = new Geom_Plane(gp_Pln(gp::XOY()));
  const auto pair = [&](const occ::handle<Geom_Plane>& second) {
    TopoDS_Compound both;
    BRep_Builder builder;
    builder.MakeCompound(both);
    builder.Add(both, BRepBuilderAPI_MakeFace(plane, left, true).Face());
    builder.Add(both, BRepBuilderAPI_MakeFace(second, right, true).Face());
    return both;
  };
  const ShapeMap one = smooth_seams(pair(plane));
  CHECK(one.Extent() == 1);
  if (one.Extent() == 1) {
    CHECK(one(1).IsSame(shared));
  }
  const occ::handle<Geom_Plane> other = new Geom_Plane(gp_Pln(gp::XOY()));
  CHECK(smooth_seams(pair(other)).Extent() == 0);
}

void test_named_pieces() {
  const TopoDS_Shape first = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape second = BRepPrimAPI_MakeBox(gp_Pnt(10.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(first, second).Shape();
  CHECK(smooth_seams(fused).Extent() == 0);
  // The two top faces (at z 10).
  std::vector<TopoDS_Shape> tops;
  for (TopExp_Explorer it(fused, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(middle.Z() - 10.0) < 1e-9) {
      tops.push_back(it.Current());
    }
  }
  CHECK(tops.size() == 2);
  if (tops.size() != 2) {
    return;
  }
  const mitcad::geometry::Shape pieces(fused, {{tops[0], {"F1:top#0"}}, {tops[1], {"F1:top#1"}}});
  CHECK(smooth_seams(pieces.occt(), &pieces).Extent() == 1);
  const mitcad::geometry::Shape apart(fused, {{tops[0], {"F1:top#0"}}, {tops[1], {"F2:top#0"}}});
  CHECK(smooth_seams(apart.occt(), &apart).Extent() == 0);
  // The pieces of a mirror's copy (mitcad#2148): pieces too.
  const mitcad::geometry::Shape copied(fused,
                                       {{tops[0], {"F4:inst1(F1:top#0)"}}, {tops[1], {"F4:inst1(F1:top#1)"}}});
  CHECK(smooth_seams(copied.occt(), &copied).Extent() == 1);
}

void test_unsplit_names() {
  using mitcad::geometry::unsplit_face_name;
  CHECK(unsplit_face_name("F5:fillet(E{F2:a|F2:b})#0") == "F5:fillet(E{F2:a|F2:b})");
  CHECK(unsplit_face_name("F3:side0#0#1") == "F3:side0");
  CHECK(unsplit_face_name("F3:side0") == "F3:side0");
  CHECK(unsplit_face_name("F3:side(c1[c4,c2])") == "F3:side(c1[c4,c2])");
  // Wherever the piece numbers stand (mitcad#2148).
  CHECK(unsplit_face_name("F4:inst1(F2:side(c6[c17,c18])#1)") == "F4:inst1(F2:side(c6[c17,c18]))");
  CHECK(unsplit_face_name("F4:inst1(F2:side(c6)#1)#0") == "F4:inst1(F2:side(c6))");
  CHECK(unsplit_face_name("F7:inst2(F4:inst1(F2:top#3)#1)") == "F7:inst2(F4:inst1(F2:top))");
  // A '#' not followed by a piece number stays.
  CHECK(unsplit_face_name("F3:side#a") == "F3:side#a");
  CHECK(unsplit_face_name("F3:side#") == "F3:side#");
}

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kPi = 3.14159265358979323846;

mitcad::geometry::PathCurve line_curve(const char* name, const gp_Pnt& a, const gp_Pnt& b) {
  mitcad::geometry::PathCurve piece;
  piece.name = name;
  piece.curve.kind = mitcad::geometry::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// An arc in the XY plane about `center`, from the angle `first` to `last`
// measured from `x_axis` towards normal x x_axis (normal +Z).
mitcad::geometry::PathCurve arc_curve(const char* name, const gp_Pnt& center, const gp_Dir& x_axis,
                                      double radius, double first, double last) {
  mitcad::geometry::PathCurve piece;
  piece.name = name;
  mitcad::geometry::ModelCurve& m = piece.curve;
  m.kind = mitcad::geometry::ModelCurveKind::Conic;
  m.center = center;
  m.normal = gp::DZ();
  m.x_axis = x_axis;
  m.major = radius;
  m.minor = radius;
  m.first = first;
  m.last = last;
  return piece;
}

// A circle of diameter 20 piped along the path (faces F2:side0#k, F2:start,
// F2:end).
ShapePtr piped(const mitcad::geometry::Path& path) {
  mitcad::geometry::PipeSpec spec;
  spec.feature = "F2";
  spec.path = path;
  spec.size = 20.0;
  return mitcad::geometry::pipe(spec);
}

// Along +X from the origin 25, then a quarter of radius 30 on to (55, 30).
mitcad::geometry::Path line_and_arc() {
  return {line_curve("c1", gp_Pnt(0, 0, 0), gp_Pnt(25, 0, 0)),
          arc_curve("c2", gp_Pnt(25, 30, 0), gp_Dir(0, -1, 0), 30.0, 0.0, 0.5 * kPi)};
}

// The edges drawn: those not left out as smooth seams.
int drawn(const Shape& shape) {
  return edge_count(shape.occt()) - smooth_seams(shape.occt(), &shape).Extent();
}

// The faces whose names, without piece numbers, are `name`.
std::vector<int> pieces_of(const Shape& shape, const std::string& name) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& each : shape.face_names(i)) {
      if (mitcad::geometry::unsplit_face_name(each) == name) {
        found.push_back(i);
        break;
      }
    }
  }
  return found;
}

// The edges between faces `a` and `b`.
std::vector<TopoDS_Shape> edges_between(const Shape& shape, int a, int b) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces_at);
  std::vector<TopoDS_Shape> found;
  for (int i = 1; i <= faces_at.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = faces_at(i);
    if (faces.Extent() != 2) {
      continue;
    }
    const int f = shape.face_index(faces.First());
    const int g = shape.face_index(faces.Last());
    if ((f == a && g == b) || (f == b && g == a)) {
      found.push_back(faces_at.FindKey(i));
    }
  }
  return found;
}

GeomAbs_SurfaceType type_of(const Shape& shape, int face) {
  return BRepAdaptor_Surface(shape.face(face), false).GetType();
}

std::size_t groups_of(const Shape& shape) {
  const std::vector<std::uint32_t> groups = mitcad::geometry::smooth_surface_groups(shape);
  CHECK(static_cast<int>(groups.size()) == shape.face_count());
  return std::set<std::uint32_t>(groups.begin(), groups.end()).size();
}

void test_line_and_arc_pipe() {
  const ShapePtr pipe = piped(line_and_arc());
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  CHECK(sides.size() == 2);
  if (sides.size() != 2) {
    return;
  }
  // The reported case is a cylinder and a torus (read from pipe_shell's
  // sweep of a circle along a line and an arc).
  const GeomAbs_SurfaceType first = type_of(*pipe, sides[0]);
  const GeomAbs_SurfaceType second = type_of(*pipe, sides[1]);
  CHECK((first == GeomAbs_Cylinder && second == GeomAbs_Torus) ||
        (first == GeomAbs_Torus && second == GeomAbs_Cylinder));
  CHECK(mitcad::geometry::different_analytic_surfaces(pipe->face(sides[0]), pipe->face(sides[1])));
  // The circle between them: not a smooth seam, though they meet
  // tangentially.
  const ShapeMap seams = smooth_seams(pipe->occt(), pipe.get());
  const std::vector<TopoDS_Shape> between = edges_between(*pipe, sides[0], sides[1]);
  CHECK(between.size() == 1);
  for (const TopoDS_Shape& edge : between) {
    CHECK(!seams.Contains(edge));
    CHECK(mitcad::geometry::smooth_across(TopoDS::Edge(edge), pipe->face(sides[0]), pipe->face(sides[1])));
  }
  // The two seams, along the cylinder and round the torus: left out.
  CHECK(edge_count(pipe->occt()) == 5);
  CHECK(seams.Extent() == 2);
  for (int i = 1; i <= seams.Extent(); ++i) {
    bool closed = false;
    for (const int side : sides) {
      closed = closed || BRep_Tool::IsClosed(TopoDS::Edge(seams(i)), pipe->face(side));
    }
    CHECK(closed);
  }
  CHECK(drawn(*pipe) == 3);
  // model_render's surfaces: the four faces apart.
  CHECK(groups_of(*pipe) == 4);
}

void test_line_arc_line_pipe() {
  mitcad::geometry::Path path = line_and_arc();
  path.push_back(line_curve("c3", gp_Pnt(55, 30, 0), gp_Pnt(55, 60, 0)));
  const ShapePtr pipe = piped(path);
  CHECK(pieces_of(*pipe, "F2:side0").size() == 3);
  // Both circles between the pieces, the three seams left out.
  CHECK(edge_count(pipe->occt()) == 7);
  CHECK(drawn(*pipe) == 4);
  CHECK(groups_of(*pipe) == 5);
}

void test_two_arcs_of_one_circle() {
  // A quarter of radius 30 about (0, 30) from the origin and the next
  // quarter: one torus in two pieces.
  const ShapePtr pipe = piped({arc_curve("c1", gp_Pnt(0, 30, 0), gp_Dir(0, -1, 0), 30.0, 0.0, 0.5 * kPi),
                               arc_curve("c2", gp_Pnt(0, 30, 0), gp_Dir(0, -1, 0), 30.0, 0.5 * kPi, kPi)});
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  CHECK(sides.size() == 2);
  if (sides.size() == 2) {
    CHECK(!mitcad::geometry::different_analytic_surfaces(pipe->face(sides[0]), pipe->face(sides[1])));
  }
  CHECK(edge_count(pipe->occt()) == 5);
  CHECK(drawn(*pipe) == 2);
  // The torus's pieces one surface, each cap its own.
  CHECK(groups_of(*pipe) == 3);
}

void test_two_collinear_lines() {
  const ShapePtr pipe =
      piped({line_curve("c1", gp_Pnt(0, 0, 0), gp_Pnt(20, 0, 0)), line_curve("c2", gp_Pnt(20, 0, 0), gp_Pnt(40, 0, 0))});
  // One cylinder, whether in one piece or two: only the caps' circles.
  CHECK(drawn(*pipe) == 2);
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  if (sides.size() == 2) {
    for (const TopoDS_Shape& edge : edges_between(*pipe, sides[0], sides[1])) {
      CHECK(smooth_seams(pipe->occt(), pipe.get()).Contains(edge));
    }
  }
  CHECK(groups_of(*pipe) == 3);
}

void test_mirrored_pipe() {
  // GitHub issue 516: a mirror's copy and its original show the same
  // edges, the circle between the cylinder and the torus on both.
  const ShapePtr original = piped(line_and_arc());
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(-20, 0, 0), gp::DX()));
  BRepBuilderAPI_Transform copy(original->occt(), mirror, true);
  CHECK(copy.IsDone());
  if (!copy.IsDone()) {
    return;
  }
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < original->face_count(); ++i) {
    mitcad::geometry::NameList names;
    for (const std::string& name : original->face_names(i)) {
      names.push_back("F4:inst1(" + name + ")");
    }
    faces.push_back({copy.ModifiedShape(original->face(i)), names});
  }
  const Shape mirrored(copy.Shape(), faces);
  CHECK(pieces_of(mirrored, "F4:inst1(F2:side0)").size() == 2);
  CHECK(drawn(mirrored) == 3);
  CHECK(drawn(mirrored) == drawn(*original));
  CHECK(smooth_seams(mirrored.occt(), &mirrored).Extent() == 2);
}

TopoDS_Face face_on(const occ::handle<Geom_Surface>& surface, double u0, double u1, double v0, double v1) {
  return BRepBuilderAPI_MakeFace(surface, u0, u1, v0, v1, 1.0e-7).Face();
}

void test_analytic_surfaces() {
  using mitcad::geometry::different_analytic_surfaces;
  const gp_Pnt origin(0, 0, 0);
  const auto same = [](const TopoDS_Face& a, const TopoDS_Face& b) {
    return !different_analytic_surfaces(a, b) && !different_analytic_surfaces(b, a);
  };
  const auto apart = [](const TopoDS_Face& a, const TopoDS_Face& b) {
    return different_analytic_surfaces(a, b) && different_analytic_surfaces(b, a);
  };
  // Noise below the tolerances: a tenth of them.
  const double noise = 0.1 * mitcad::geometry::kOneSurfaceLength;

  // Spheres: the centre and the radius only.
  const auto sphere = [](const gp_Ax3& frame, double radius) {
    return face_on(new Geom_SphericalSurface(frame, radius), 0.0, kPi, -0.25 * kPi, 0.25 * kPi);
  };
  const TopoDS_Face ball = sphere(gp_Ax3(origin, gp::DZ(), gp::DX()), 10.0);
  CHECK(same(ball, sphere(gp_Ax3(gp_Pnt(0, 0, noise), gp::DX(), gp::DY()), 10.0 + noise)));
  CHECK(apart(ball, sphere(gp_Ax3(origin, gp::DZ(), gp::DX()), 10.5)));
  CHECK(apart(ball, sphere(gp_Ax3(gp_Pnt(0.01, 0, 0), gp::DZ(), gp::DX()), 10.0)));

  // Tori: the axis line, the centre and both radii.
  const auto torus = [](const gp_Ax3& frame, double major, double minor) {
    return face_on(new Geom_ToroidalSurface(frame, major, minor), 0.0, kPi, 0.0, kPi);
  };
  const TopoDS_Face ring = torus(gp_Ax3(origin, gp::DZ(), gp::DX()), 30.0, 10.0);
  CHECK(same(ring, torus(gp_Ax3(gp_Pnt(noise, 0, 0), gp::DZ().Reversed(), gp::DY()), 30.0 + noise, 10.0 - noise)));
  CHECK(apart(ring, torus(gp_Ax3(origin, gp::DZ(), gp::DX()), 30.0, 9.0)));
  CHECK(apart(ring, torus(gp_Ax3(origin, gp::DZ(), gp::DX()), 31.0, 10.0)));
  CHECK(apart(ring, torus(gp_Ax3(gp_Pnt(0, 0, 5), gp::DZ(), gp::DX()), 30.0, 10.0)));
  CHECK(apart(ring, torus(gp_Ax3(origin, gp::DX(), gp::DY()), 30.0, 10.0)));

  // Cylinders: the axis as a line, either way, and the radius.
  const auto cylinder = [](const gp_Ax3& frame, double radius) {
    return face_on(new Geom_CylindricalSurface(frame, radius), 0.0, kPi, 0.0, 10.0);
  };
  const TopoDS_Face rod = cylinder(gp_Ax3(origin, gp::DZ(), gp::DX()), 10.0);
  CHECK(same(rod, cylinder(gp_Ax3(gp_Pnt(0, 0, 50), gp::DZ().Reversed(), gp::DY()), 10.0 + noise)));
  CHECK(apart(rod, cylinder(gp_Ax3(gp_Pnt(1, 0, 0), gp::DZ(), gp::DX()), 10.0)));
  CHECK(apart(rod, cylinder(gp_Ax3(origin, gp::DZ(), gp::DX()), 11.0)));

  // Cones: the apex, the axis line and the half-angle; the same cone
  // through the apex with its axis the other way (the other nappe).
  const double half = kPi / 6.0;
  const auto cone = [](const gp_Ax3& frame, double angle, double radius) {
    return face_on(new Geom_ConicalSurface(frame, angle, radius), 0.0, kPi, 1.0, 5.0);
  };
  const TopoDS_Face funnel = cone(gp_Ax3(gp_Pnt(0, 0, 10), gp::DZ(), gp::DX()), half, 10.0 * std::tan(half));
  CHECK(same(funnel, cone(gp_Ax3(gp_Pnt(0, 0, -20), gp::DZ().Reversed(), gp::DY()), half, 20.0 * std::tan(half))));
  CHECK(apart(funnel, cone(gp_Ax3(gp_Pnt(0, 0, 10), gp::DZ(), gp::DX()), kPi / 5.0, 10.0 * std::tan(kPi / 5.0))));
  CHECK(apart(funnel, cone(gp_Ax3(gp_Pnt(0, 0, 11), gp::DZ(), gp::DX()), half, 10.0 * std::tan(half))));

  // Planes: the plane itself, its normal either way.
  const auto plane = [](const gp_Ax3& frame) { return face_on(new Geom_Plane(frame), 0.0, 10.0, 0.0, 10.0); };
  const TopoDS_Face floor = plane(gp_Ax3(origin, gp::DZ(), gp::DX()));
  CHECK(same(floor, plane(gp_Ax3(gp_Pnt(5, 5, noise), gp::DZ().Reversed(), gp::DY()))));
  CHECK(apart(floor, plane(gp_Ax3(gp_Pnt(0, 0, 0.01), gp::DZ(), gp::DX()))));

  // Types: a cylinder and a torus, a plane and a sphere.
  CHECK(apart(rod, ring));
  CHECK(apart(floor, ball));

  // A B-spline is never judged, not even against the surface it was made
  // from or a plane.
  const occ::handle<Geom_RectangularTrimmedSurface> bounded = new Geom_RectangularTrimmedSurface(
      new Geom_CylindricalSurface(gp_Ax3(origin, gp::DZ(), gp::DX()), 10.0), 0.0, kPi, 0.0, 10.0);
  const occ::handle<Geom_BSplineSurface> spline = GeomConvert::SurfaceToBSplineSurface(bounded);
  const TopoDS_Face free_form = BRepBuilderAPI_MakeFace(spline, 1.0e-7).Face();
  CHECK(same(free_form, rod));
  CHECK(same(free_form, floor));
}

// A cylinder whose side face has lost its surface, its edges' p-curves on
// it stored on no surface (mitcad#3047): what OCCT's BRepTools_Modifier
// leaves of a B-spline face it rebuilds from its triangulation alone (the
// B-spline conversion of a drawn body's GTransform). The side face is
// returned in `side`, a cap in `cap`.
TopoDS_Shape cylinder_without_side_surface(TopoDS_Face& side, TopoDS_Face& cap) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape();
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      side = face;
    } else if (cap.IsNull()) {
      cap = face;
    }
  }
  CHECK(!side.IsNull() && !cap.IsNull());
  if (side.IsNull()) {
    return cylinder;
  }
  // The p-curves of the side's edges, a seam's both.
  struct OnSide {
    TopoDS_Edge edge;
    occ::handle<Geom2d_Curve> pcurve;
    occ::handle<Geom2d_Curve> reversed;
  };
  std::vector<OnSide> edges;
  const TopoDS_Face forward = TopoDS::Face(side.Oriented(TopAbs_FORWARD));
  std::set<const TopoDS_TShape*> seen;
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current().Oriented(TopAbs_FORWARD));
    if (!seen.insert(edge.TShape().get()).second || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    OnSide on{edge, BRep_Tool::CurveOnSurface(edge, forward, first, last), {}};
    if (BRep_Tool::IsClosed(edge, forward)) {
      const TopoDS_Edge back = TopoDS::Edge(edge.Oriented(TopAbs_REVERSED));
      on.reversed = BRep_Tool::CurveOnSurface(back, forward, first, last);
    }
    edges.push_back(on);
  }
  // The surface taken away, the p-curves stored again on the face, now on
  // no surface.
  occ::down_cast<BRep_TFace>(side.TShape())->Surface(occ::handle<Geom_Surface>());
  BRep_Builder builder;
  for (const OnSide& on : edges) {
    if (on.reversed.IsNull()) {
      builder.UpdateEdge(on.edge, on.pcurve, forward, BRep_Tool::Tolerance(on.edge));
    } else {
      builder.UpdateEdge(on.edge, on.pcurve, on.reversed, forward, BRep_Tool::Tolerance(on.edge));
    }
  }
  return cylinder;
}

// A face without a surface whose edges keep p-curves on it (mitcad#3047,
// GitHub #1038: the view crashed in OCCT's continuity test on a Scale
// preview's body): smooth_across gives false for its seam and for its
// edge to a cap, without asking OCCT, and smooth_seams leaves all of its
// edges drawn. A whole cylinder beside it keeps its seam hidden, a box
// all its edges drawn.
void test_face_without_surface() {
  TopoDS_Face side;
  TopoDS_Face cap;
  const TopoDS_Shape bare = cylinder_without_side_surface(side, cap);
  if (side.IsNull() || cap.IsNull()) {
    return;
  }
  CHECK(!mitcad::geometry::has_surface(side));
  CHECK(mitcad::geometry::has_surface(cap));
  // The state OCCT's test does not survive: p-curves found on the face.
  TopoDS_Edge seam;
  TopoDS_Edge rim;
  for (TopExp_Explorer it(side, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::IsClosed(edge, side)) {
      seam = edge;
    } else if (!BRep_Tool::Degenerated(edge)) {
      for (TopExp_Explorer at(cap, TopAbs_EDGE); at.More(); at.Next()) {
        if (at.Current().IsSame(edge)) {
          rim = edge;
        }
      }
    }
  }
  CHECK(!seam.IsNull() && !rim.IsNull());
  if (seam.IsNull() || rim.IsNull()) {
    return;
  }
  double first = 0.0;
  double last = 0.0;
  CHECK(!BRep_Tool::CurveOnSurface(seam, side, first, last).IsNull());
  CHECK(!BRep_Tool::CurveOnSurface(rim, side, first, last).IsNull());

  CHECK(!mitcad::geometry::smooth_across(seam, side, side));
  CHECK(!mitcad::geometry::smooth_across(rim, side, cap));
  CHECK(!mitcad::geometry::smooth_across(rim, cap, side));
  CHECK(smooth_seams(bare).Extent() == 0);

  // Beside a whole cylinder and a box: the cylinder's seam alone.
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  builder.Add(all, bare);
  const TopoDS_Shape whole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20, 0, 0), gp::DZ()), 5.0, 10.0).Shape();
  builder.Add(all, whole);
  builder.Add(all, BRepPrimAPI_MakeBox(gp_Pnt(40, 0, 0), 20.0, 20.0, 10.0).Shape());
  const ShapeMap seams = smooth_seams(all);
  CHECK(seams.Extent() == 1);
  for (int i = 1; i <= seams.Extent(); ++i) {
    bool of_whole = false;
    for (TopExp_Explorer it(whole, TopAbs_EDGE); it.More(); it.Next()) {
      of_whole = of_whole || it.Current().IsSame(seams(i));
    }
    CHECK(of_whole);
  }
}

// More edges than smooth_seams judges one after another (mitcad#5649): they
// are judged on all cores, and the seams are the same, in the edges' order:
// each cylinder's seam, and between each pair of named top pieces the edge
// that splits them.
void test_many_edges() {
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  constexpr int kCylinders = 30;
  for (int i = 0; i < kCylinders; ++i) {
    builder.Add(all,
                BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0 * i, 0.0, 0.0), gp::DZ()), 5.0, 10.0).Shape());
  }
  std::vector<mitcad::geometry::Shape::NamedFace> named;
  constexpr int kPairs = 4;
  for (int k = 0; k < kPairs; ++k) {
    const double y = 40.0 + 30.0 * k;
    const TopoDS_Shape first = BRepPrimAPI_MakeBox(gp_Pnt(0.0, y, 0.0), 10.0, 10.0, 10.0).Shape();
    const TopoDS_Shape second = BRepPrimAPI_MakeBox(gp_Pnt(10.0, y, 0.0), 10.0, 10.0, 10.0).Shape();
    const TopoDS_Shape fused = BRepAlgoAPI_Fuse(first, second).Shape();
    int piece = 0;
    for (TopExp_Explorer it(fused, TopAbs_FACE); it.More(); it.Next()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
      const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                          0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
      if (surface.GetType() == GeomAbs_Plane && std::abs(middle.Z() - 10.0) < 1e-9) {
        named.push_back({it.Current(), {"F" + std::to_string(k + 1) + ":top#" + std::to_string(piece)}});
        ++piece;
      }
    }
    CHECK(piece == 2);
    builder.Add(all, fused);
  }
  CHECK(edge_count(all) > 64);
  const mitcad::geometry::Shape shape(all, named);
  const ShapeMap seams = smooth_seams(shape.occt(), &shape);
  CHECK(seams.Extent() == kCylinders + kPairs);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(all, TopAbs_EDGE, TopAbs_FACE, faces_at);
  int previous = 0;
  bool ordered = true;
  for (int i = 1; i <= seams.Extent(); ++i) {
    const int at = faces_at.FindIndex(seams(i));
    ordered = ordered && at > previous;
    previous = at;
  }
  CHECK(ordered);
  // Without the names: the cylinders' seams alone.
  CHECK(smooth_seams(all).Extent() == kCylinders);
}

// Pieces on different surfaces where one or both are free-form
// (mitcad#5959).

// One cubic Bezier span through the poles as a path curve.
mitcad::geometry::PathCurve spline_curve(const char* name, const std::vector<gp_Pnt>& poles) {
  mitcad::geometry::PathCurve piece;
  piece.name = name;
  mitcad::geometry::ModelCurve& m = piece.curve;
  m.kind = mitcad::geometry::ModelCurveKind::BSpline;
  m.degree = static_cast<int>(poles.size()) - 1;
  m.poles = poles;
  for (std::size_t i = 0; i < 2 * poles.size(); ++i) {
    m.knots.push_back(i < poles.size() ? 0.0 : 1.0);
  }
  return piece;
}

bool free_form(const Shape& shape, int face) {
  const GeomAbs_SurfaceType type = type_of(shape, face);
  return type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Cone && type != GeomAbs_Sphere &&
         type != GeomAbs_Torus;
}

// Every edge between two of the `sides` (pieces of one face) is drawn,
// though the pieces meet tangentially there, and the pieces are on
// different surfaces whichever comes first; `joins` such edges in all.
void check_joins_drawn(const Shape& shape, const std::vector<int>& sides, std::size_t joins, const char* what) {
  const ShapeMap seams = smooth_seams(shape.occt(), &shape);
  std::size_t found = 0;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    for (std::size_t j = i + 1; j < sides.size(); ++j) {
      const TopoDS_Face first = shape.face(sides[i]);
      const TopoDS_Face second = shape.face(sides[j]);
      for (const TopoDS_Shape& edge : edges_between(shape, sides[i], sides[j])) {
        ++found;
        std::printf("%s: a join between a %s and a %s piece\n", what,
                    free_form(shape, sides[i]) ? "free-form" : "analytic",
                    free_form(shape, sides[j]) ? "free-form" : "analytic");
        CHECK(!seams.Contains(edge));
        CHECK(mitcad::geometry::smooth_across(TopoDS::Edge(edge), first, second));
        CHECK(mitcad::geometry::different_piece_surfaces(TopoDS::Edge(edge), first, second));
        CHECK(mitcad::geometry::different_piece_surfaces(TopoDS::Edge(edge), second, first));
      }
    }
  }
  CHECK(found == joins);
}

// Along +X from the origin 25, a cubic tangent to it turning left (a radius
// of 60 at its ends, 21 in its middle) on to (55, 30) heading +Y, and on
// up 30: two lines joined by a tangent spline, as reported.
void test_line_spline_line_pipe() {
  const ShapePtr pipe =
      piped({line_curve("c1", gp_Pnt(0, 0, 0), gp_Pnt(25, 0, 0)),
             spline_curve("c2", {gp_Pnt(25, 0, 0), gp_Pnt(45, 0, 0), gp_Pnt(55, 10, 0), gp_Pnt(55, 30, 0)}),
             line_curve("c3", gp_Pnt(55, 30, 0), gp_Pnt(55, 60, 0))});
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  CHECK(sides.size() == 3);
  if (sides.size() != 3) {
    return;
  }
  int free_pieces = 0;
  for (const int side : sides) {
    free_pieces += free_form(*pipe, side) ? 1 : 0;
  }
  CHECK(free_pieces >= 1);
  // Both circles between the pieces drawn, the three seams left out.
  check_joins_drawn(*pipe, sides, 2, "line, spline and line");
  CHECK(edge_count(pipe->occt()) == 7);
  CHECK(drawn(*pipe) == 4);
  CHECK(groups_of(*pipe) == 5);
}

// A cubic turning right (a radius of 30 where it ends) on to the origin of
// line_and_arc's arc, heading +X there, and that arc turning left.
mitcad::geometry::PathCurve spline_into_arc() {
  return spline_curve("c1", {gp_Pnt(-5, -20, 0), gp_Pnt(0, -5, 0), gp_Pnt(15, 0, 0), gp_Pnt(25, 0, 0)});
}

void test_spline_and_arc_pipe() {
  const ShapePtr pipe =
      piped({spline_into_arc(), arc_curve("c2", gp_Pnt(25, 30, 0), gp_Dir(0, -1, 0), 30.0, 0.0, 0.5 * kPi)});
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  CHECK(sides.size() == 2);
  if (sides.size() != 2) {
    return;
  }
  CHECK(free_form(*pipe, sides[0]) || free_form(*pipe, sides[1]));
  check_joins_drawn(*pipe, sides, 1, "spline and arc");
  CHECK(edge_count(pipe->occt()) == 5);
  CHECK(drawn(*pipe) == 3);
  CHECK(groups_of(*pipe) == 4);
}

// Two tangent splines of different curvature where they meet (the first
// turning right with a radius of 30, the second left with 15): two
// free-form pieces, told apart by their curvatures across the join.
void test_spline_and_spline_pipe() {
  const ShapePtr pipe = piped(
      {spline_into_arc(),
       spline_curve("c2", {gp_Pnt(25, 0, 0), gp_Pnt(35, 0, 0), gp_Pnt(50, 10, 0), gp_Pnt(55, 30, 0)})});
  const std::vector<int> sides = pieces_of(*pipe, "F2:side0");
  CHECK(sides.size() == 2);
  if (sides.size() != 2) {
    return;
  }
  CHECK(free_form(*pipe, sides[0]) && free_form(*pipe, sides[1]));
  check_joins_drawn(*pipe, sides, 1, "spline and spline");
  CHECK(groups_of(*pipe) == 4);
}

// A bicubic Bezier patch over x from x0 to x0 + 30 (u) and y from 0 to 30
// (v), its poles' heights z[u][v]; its normal +Z where it is flat.
occ::handle<Geom_BSplineSurface> patch(double x0, const double (&z)[4][4]) {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      poles(i + 1, j + 1) = gp_Pnt(x0 + 10.0 * i, 10.0 * j, z[i][j]);
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities(1) = 4;
  multiplicities(2) = 4;
  return new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
}

// Two faces on `left` and `right` sewn along the edge they share, named as
// the two pieces of one fillet face.
Shape sewn_pieces(const occ::handle<Geom_Surface>& left, const occ::handle<Geom_Surface>& right) {
  const TopoDS_Face a = BRepBuilderAPI_MakeFace(left, 1.0e-7).Face();
  const TopoDS_Face b = BRepBuilderAPI_MakeFace(right, 1.0e-7).Face();
  BRepBuilderAPI_Sewing sewing(1.0e-6);
  sewing.Add(a);
  sewing.Add(b);
  sewing.Perform();
  return Shape(sewing.SewedShape(), {{sewing.Modified(a), {"F3:fillet(E{F1:a|F1:b})#0"}},
                                     {sewing.Modified(b), {"F3:fillet(E{F1:a|F1:b})#1"}}});
}

// The one edge between the two pieces of sewn_pieces, null when not found.
TopoDS_Edge piece_edge(const Shape& shape, TopoDS_Face& first, TopoDS_Face& second) {
  const std::vector<int> sides = pieces_of(shape, "F3:fillet(E{F1:a|F1:b})");
  CHECK(sides.size() == 2);
  if (sides.size() != 2) {
    return TopoDS_Edge();
  }
  first = shape.face(sides[0]);
  second = shape.face(sides[1]);
  const std::vector<TopoDS_Shape> between = edges_between(shape, sides[0], sides[1]);
  CHECK(between.size() == 1);
  return between.size() == 1 ? TopoDS::Edge(between.front()) : TopoDS_Edge();
}

// A free-form face split on one surface keeps its split hidden: a wavy
// patch cut in two at u 0.4, each piece on its own segment of the surface
// (two surfaces of OCCT's, which no name-free rule takes as one); and two
// free-form pieces meeting tangentially whose curvatures across the edge
// differ (a flat patch and one curving up from it) are two surfaces, their
// edge drawn.
void test_free_form_pieces() {
  const double wavy[4][4] = {{0, 2, 1, 0}, {3, 5, 4, 2}, {1, 2, 6, 3}, {0, 1, 2, 0}};
  const occ::handle<Geom_BSplineSurface> whole = patch(0.0, wavy);
  const occ::handle<Geom_BSplineSurface> left = occ::down_cast<Geom_BSplineSurface>(whole->Copy());
  const occ::handle<Geom_BSplineSurface> right = occ::down_cast<Geom_BSplineSurface>(whole->Copy());
  left->Segment(0.0, 0.4, 0.0, 1.0);
  right->Segment(0.4, 1.0, 0.0, 1.0);
  const Shape split = sewn_pieces(left, right);
  CHECK(edge_count(split.occt()) == 7);
  TopoDS_Face first;
  TopoDS_Face second;
  const TopoDS_Edge cut = piece_edge(split, first, second);
  if (!cut.IsNull()) {
    CHECK(mitcad::geometry::smooth_across(cut, first, second));
    CHECK(!mitcad::geometry::different_piece_surfaces(cut, first, second));
    CHECK(!mitcad::geometry::different_piece_surfaces(cut, second, first));
    CHECK(smooth_seams(split.occt(), &split).Contains(cut));
  }
  CHECK(drawn(split) == 6);
  CHECK(groups_of(split) == 1);
  // Without the names, two surfaces: the edge drawn.
  CHECK(smooth_seams(split.occt()).Extent() == 0);

  const double flat[4][4] = {};
  const double rising[4][4] = {{0, 0, 0, 0}, {0, 0, 0, 0}, {4, 4, 4, 4}, {12, 12, 12, 12}};
  const Shape bent = sewn_pieces(patch(0.0, flat), patch(30.0, rising));
  const TopoDS_Edge crease = piece_edge(bent, first, second);
  if (!crease.IsNull()) {
    CHECK(mitcad::geometry::smooth_across(crease, first, second));
    CHECK(mitcad::geometry::different_piece_surfaces(crease, first, second));
    CHECK(mitcad::geometry::different_piece_surfaces(crease, second, first));
    CHECK(!smooth_seams(bent.occt(), &bent).Contains(crease));
  }
  CHECK(drawn(bent) == 7);
  CHECK(groups_of(bent) == 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(smooth_seams) {
  test::guarded("box", test::test_box);
  test::guarded("cylinder and sphere", test::test_cylinder_and_sphere);
  test::guarded("hole", test::test_hole);
  test::guarded("filleted plate", test::test_filleted_plate);
  test::guarded("teardrop and smooth profiles", test::test_teardrop_and_smooth_profiles);
  test::guarded("one plane", test::test_one_plane);
  test::guarded("named pieces", test::test_named_pieces);
  test::guarded("unsplit names", test::test_unsplit_names);
  test::guarded("line and arc pipe", test::test_line_and_arc_pipe);
  test::guarded("line, arc and line pipe", test::test_line_arc_line_pipe);
  test::guarded("two arcs of one circle", test::test_two_arcs_of_one_circle);
  test::guarded("two collinear lines", test::test_two_collinear_lines);
  test::guarded("mirrored pipe", test::test_mirrored_pipe);
  test::guarded("analytic surfaces", test::test_analytic_surfaces);
  test::guarded("face without surface", test::test_face_without_surface);
  test::guarded("many edges", test::test_many_edges);
  test::guarded("line, spline and line pipe", test::test_line_spline_line_pipe);
  test::guarded("spline and arc pipe", test::test_spline_and_arc_pipe);
  test::guarded("spline and spline pipe", test::test_spline_and_spline_pipe);
  test::guarded("free-form pieces", test::test_free_form_pieces);
  if (test::failures == 0) {
    std::puts("test_smooth_seams: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
