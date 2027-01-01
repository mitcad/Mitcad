// SPDX-License-Identifier: MIT
// Check Geometry (mitcad#3113): what is wrong with a body's B-rep, each
// finding with what it is about.
//
// A box, a cylinder and a prism with a 1.7 degree knife edge are clean: no
// finding, valid. A box's five faces as a shell are a surface body with one
// opening (its four free edges, closed, 40 mm round), an opening it is
// expected to have; the same shell as a solid has the same loop as invalid
// geometry. Two squares 0.05 mm apart give one gap between their facing
// edges (0.05 mm, the corners where only their ends come close are none),
// none within a 0.01 mm limit; two squares edge to edge, not joined, a gap of
// 0. Three fins on one edge: a non-manifold edge. Two triangles sharing one
// corner: a non-manifold vertex, a warning on a surface body. A face with a
// 0.005 mm edge: a small edge; that edge with a 0.01 mm tolerance: collapsed.
// A 10 x 0.004 mm strip: a small face. A bow-tie face: a self-intersecting
// face. Two squares through each other, and two boxes in each other:
// intersecting faces, not looked for when the check is off. One face of the
// open box turned over: that face, and only it, against its neighbours. A box
// turned inside out: inside out. The check reads its body only.
//
// mitcad#3307: two squares 0.05 mm apart as two bodies have no gap alone
// and one between them, also where moves and a mirror place them, none
// within 0.01 mm. A face whose surface folds back over itself is a face
// crossing itself, at the fold; a tight hairpin bend, a sphere, a torus
// and a cylinder have no fold.
//
// mitcad#7139: a cancel stops the check of sixteen boxes in each other
// wherever it is, in its own passes and among the crossing faces, and the
// gaps between two bodies of forty strips; a source that never says yes
// changes nothing, and is asked before each edge and face.

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <limits>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The shape with its faces named T:f0, T:f1, ... in the order they are
// explored.
Shape named(const TopoDS_Shape& shape) {
  std::vector<Shape::NamedFace> faces;
  int index = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"T:f" + std::to_string(index++)}});
  }
  return Shape(shape, faces);
}

// A planar face through the points, in order, closed.
TopoDS_Face polygon(const std::vector<gp_Pnt>& points) {
  BRepBuilderAPI_MakePolygon outline;
  for (const gp_Pnt& p : points) {
    outline.Add(p);
  }
  outline.Close();
  BRepBuilderAPI_MakeFace face(outline.Wire(), true);
  CHECK(face.IsDone());
  return face.Face();
}

TopoDS_Compound compound(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound out;
  builder.MakeCompound(out);
  for (const TopoDS_Shape& shape : shapes) {
    builder.Add(out, shape);
  }
  return out;
}

// A 10 mm cube's faces but its top one, the first of them turned over when
// asked.
TopoDS_Shell open_box(bool turn_first) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 10.0, 10.0).Shape();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  bool first = true;
  for (TopExp_Explorer f(box, TopAbs_FACE); f.More(); f.Next()) {
    double z0 = 0.0;
    double z1 = 0.0;
    TopExp_Explorer v(f.Current(), TopAbs_VERTEX);
    z0 = z1 = BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z();
    for (; v.More(); v.Next()) {
      const double z = BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z();
      z0 = std::min(z0, z);
      z1 = std::max(z1, z);
    }
    if (z0 > 9.0 && z1 > 9.0) {
      continue; // the top
    }
    builder.Add(shell, turn_first && first ? f.Current().Reversed() : f.Current());
    first = false;
  }
  return shell;
}

// The middle of the body's edge, by parameter.
gp_Pnt gap_middle(const Shape& body, int edge) {
  const BRepAdaptor_Curve curve(body.edge(edge));
  return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
}

int count_of(const GeometryCheck& check, CheckKind kind) {
  return static_cast<int>(std::count_if(check.findings.begin(), check.findings.end(),
                                        [kind](const CheckFinding& f) { return f.kind == kind; }));
}

const CheckFinding* first_of(const GeometryCheck& check, CheckKind kind) {
  for (const CheckFinding& finding : check.findings) {
    if (finding.kind == kind) {
      return &finding;
    }
  }
  return nullptr;
}

void print(const char* what, const GeometryCheck& check) {
  for (const CheckFinding& f : check.findings) {
    std::fprintf(stderr, "%s: %s %s, %zu faces, %zu edges, %zu vertices, value %g, %s\n", what,
                 check_kind_word(f.kind), check_severity_word(f.severity), f.faces.size(), f.edges.size(),
                 f.vertices.size(), f.value, f.detail.c_str());
  }
}

void test_clean_bodies() {
  const Shape box = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 40.0, 30.0, 20.0).Shape());
  const GeometryCheck checked = check_geometry(box);
  print("box", checked);
  CHECK(checked.findings.empty());
  CHECK(checked.solid);
  CHECK(checked.valid);
  CHECK(!checked.intersections_failed);
  CHECK(checked.faces == 6 && checked.edges == 12 && checked.vertices == 8);
  for (const int count : checked.counts) {
    CHECK(count == 0);
  }
  const GeometryCheck cylinder = check_geometry(named(BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape()));
  print("cylinder", cylinder);
  CHECK(cylinder.findings.empty());
  // A valid sharp edge: a prism on a triangle of 1.7 degrees.
  const TopoDS_Face sliver = polygon({gp_Pnt(0, 0, 0), gp_Pnt(50, 0, 0), gp_Pnt(50, 1.5, 0)});
  const GeometryCheck knife = check_geometry(named(BRepPrimAPI_MakePrism(sliver, gp_Vec(0, 0, 10)).Shape()));
  print("knife edge", knife);
  CHECK(knife.findings.empty());
  CHECK(knife.solid && knife.valid);
}

void test_opening_of_a_sheet_and_of_a_solid() {
  const TopoDS_Shell shell = open_box(false);
  const GeometryCheck sheet = check_geometry(named(shell));
  print("open box", sheet);
  CHECK(!sheet.solid);
  CHECK(sheet.findings.size() == 1);
  const CheckFinding* opening = first_of(sheet, CheckKind::Opening);
  CHECK(opening != nullptr);
  if (opening != nullptr) {
    CHECK(opening->severity == CheckSeverity::Opening);
    CHECK(opening->edges.size() == 4);
    CHECK(opening->faces.empty());
    CHECK(opening->closed);
    CHECK_NEAR_TOL(opening->value, 40.0, 1e-6);
    CHECK(std::abs(opening->box[2] - 10.0) < 1e-3 && std::abs(opening->box[5] - 10.0) < 1e-3);
    CHECK(std::abs(opening->at.Z() - 10.0) < 1e-6);
    // Named as a definition names it: by the four walls along it.
    CHECK(opening->opening == 0);
    CHECK(opening->free_edges.empty());
  }
  CHECK(sheet.openings.size() == 1);
  if (sheet.openings.size() == 1) {
    CHECK(sheet.openings[0].faces.size() == 4);
    CHECK(std::is_sorted(sheet.openings[0].faces.begin(), sheet.openings[0].faces.end()));
    CHECK(sheet.openings[0].index == 0);
  }
  // The same faces as a solid: a hole in it, invalid.
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  const GeometryCheck holed = check_geometry(named(solid));
  print("holed solid", holed);
  CHECK(holed.solid);
  const CheckFinding* hole = first_of(holed, CheckKind::Opening);
  CHECK(hole != nullptr && hole->severity == CheckSeverity::Invalid && hole->edges.size() == 4);
  for (const CheckFinding& finding : holed.findings) {
    CHECK(finding.severity != CheckSeverity::Opening);
  }
}

void test_gaps() {
  const TopoDS_Face left = polygon({gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(0, 10, 0)});
  const TopoDS_Face right =
      polygon({gp_Pnt(10.05, 0, 0), gp_Pnt(20.05, 0, 0), gp_Pnt(20.05, 10, 0), gp_Pnt(10.05, 10, 0)});
  const Shape apart = named(compound({left, right}));
  const GeometryCheck checked = check_geometry(apart);
  print("apart", checked);
  CHECK(count_of(checked, CheckKind::Opening) == 2);
  CHECK(count_of(checked, CheckKind::Gap) == 1);
  CHECK(checked.counts[static_cast<std::size_t>(CheckKind::Gap)] == 1);
  if (const CheckFinding* gap = first_of(checked, CheckKind::Gap)) {
    CHECK(gap->severity == CheckSeverity::Warning);
    CHECK(gap->edges.size() == 2);
    CHECK_NEAR_TOL(gap->value, 0.05, 1e-6);
    CHECK_NEAR_TOL(gap->largest, 0.05, 1e-6);
    CHECK(std::abs(gap->from.X() - 10.0) < 1e-6 && std::abs(gap->to.X() - 10.05) < 1e-6);
    CHECK(std::abs(gap->at.X() - 10.025) < 1e-6);
    // Its free edges by the openings they lie on and their middles.
    CHECK(gap->free_edges.size() == 2);
    if (gap->free_edges.size() == 2) {
      CHECK(gap->free_edges[0].edge == gap->edges[0] && gap->free_edges[1].edge == gap->edges[1]);
      CHECK(gap->free_edges[0].opening != gap->free_edges[1].opening);
      CHECK(gap->free_edges[0].middle.Distance(gap_middle(apart, gap->edges[0])) < 1e-9);
    }
  }
  CHECK(checked.openings.size() == 2);
  for (const OpeningName& name : checked.openings) {
    CHECK(name.faces.size() == 1 && name.index == 0);
  }
  GeometryCheckLimits tight;
  tight.gap = 0.01;
  CHECK(count_of(check_geometry(apart, tight), CheckKind::Gap) == 0);
  // Edge to edge without sharing the edge: a gap of 0.
  const TopoDS_Face touching =
      polygon({gp_Pnt(10, 0, 0), gp_Pnt(20, 0, 0), gp_Pnt(20, 10, 0), gp_Pnt(10, 10, 0)});
  const GeometryCheck unjoined = check_geometry(named(compound({left, touching})));
  print("unjoined", unjoined);
  CHECK(count_of(unjoined, CheckKind::Gap) == 1);
  if (const CheckFinding* gap = first_of(unjoined, CheckKind::Gap)) {
    CHECK(gap->value < 1e-6 && gap->largest < 1e-6);
  }
}

void test_non_manifold() {
  // Three fins on one edge along X.
  const TopoDS_Vertex v0 = BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, 0)).Vertex();
  const TopoDS_Vertex v1 = BRepBuilderAPI_MakeVertex(gp_Pnt(10, 0, 0)).Vertex();
  const TopoDS_Edge spine = BRepBuilderAPI_MakeEdge(v0, v1).Edge();
  std::vector<TopoDS_Shape> fins;
  for (int k = 0; k < 3; ++k) {
    const double angle = 2.0 * kPi * k / 3.0;
    const gp_Vec out(0.0, 5.0 * std::cos(angle), 5.0 * std::sin(angle));
    const TopoDS_Vertex v2 = BRepBuilderAPI_MakeVertex(gp_Pnt(10, 0, 0).Translated(out)).Vertex();
    const TopoDS_Vertex v3 = BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, 0).Translated(out)).Vertex();
    BRepBuilderAPI_MakeWire wire(spine, BRepBuilderAPI_MakeEdge(v1, v2).Edge(), BRepBuilderAPI_MakeEdge(v2, v3).Edge(),
                                 BRepBuilderAPI_MakeEdge(v3, v0).Edge());
    BRepBuilderAPI_MakeFace face(wire.Wire(), true);
    CHECK(face.IsDone());
    fins.push_back(face.Face());
  }
  const Shape fan = named(compound(fins));
  const GeometryCheck checked = check_geometry(fan);
  print("fins", checked);
  CHECK(count_of(checked, CheckKind::NonManifoldEdge) == 1);
  if (const CheckFinding* edge = first_of(checked, CheckKind::NonManifoldEdge)) {
    CHECK(edge->severity == CheckSeverity::Invalid);
    CHECK(edge->edges.size() == 1 && edge->edges.front() == fan.edge_index(spine));
  }

  // Two triangles sharing one corner only.
  const TopoDS_Vertex corner = BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, 0)).Vertex();
  const auto triangle = [&corner](const gp_Pnt& a, const gp_Pnt& b) {
    const TopoDS_Vertex va = BRepBuilderAPI_MakeVertex(a).Vertex();
    const TopoDS_Vertex vb = BRepBuilderAPI_MakeVertex(b).Vertex();
    BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(corner, va).Edge(), BRepBuilderAPI_MakeEdge(va, vb).Edge(),
                                 BRepBuilderAPI_MakeEdge(vb, corner).Edge());
    BRepBuilderAPI_MakeFace face(wire.Wire(), true);
    CHECK(face.IsDone());
    return face.Face();
  };
  const Shape bow = named(compound({triangle(gp_Pnt(10, 0, 0), gp_Pnt(0, 10, 0)),
                                    triangle(gp_Pnt(-10, 0, 0), gp_Pnt(0, -10, 0))}));
  const GeometryCheck touching = check_geometry(bow);
  print("corner", touching);
  CHECK(count_of(touching, CheckKind::NonManifoldVertex) == 1);
  if (const CheckFinding* vertex = first_of(touching, CheckKind::NonManifoldVertex)) {
    CHECK(vertex->severity == CheckSeverity::Warning);
    CHECK(vertex->vertices.size() == 1 && vertex->vertices.front() == bow.vertex_index(corner));
    CHECK(vertex->at.Distance(gp_Pnt(0, 0, 0)) < 1e-9);
  }
}

void test_small_and_collapsed_geometry() {
  const TopoDS_Face notched = polygon(
      {gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(0.005, 10, 0), gp_Pnt(0, 10, 0)});
  const GeometryCheck checked = check_geometry(named(notched));
  print("short edge", checked);
  CHECK(count_of(checked, CheckKind::SmallEdge) == 1);
  CHECK(count_of(checked, CheckKind::CollapsedEdge) == 0);
  if (const CheckFinding* small = first_of(checked, CheckKind::SmallEdge)) {
    CHECK(small->severity == CheckSeverity::Warning);
    CHECK_NEAR_TOL(small->value, 0.005, 1e-6);
    CHECK(small->edges.size() == 1);
  }
  // Under a limit of 0.001 mm it is no small edge.
  GeometryCheckLimits fine;
  fine.small = 0.001;
  CHECK(count_of(check_geometry(named(notched), fine), CheckKind::SmallEdge) == 0);
  // Such an edge within its own tolerance: collapsed. A face of its own,
  // its tolerances set before anything reads it.
  const TopoDS_Face loose = polygon(
      {gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(0.005, 10, 0), gp_Pnt(0, 10, 0)});
  int collapsed_edges = 0;
  for (TopExp_Explorer it(loose, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(edge, a, b);
    if (BRep_Tool::Pnt(a).Distance(BRep_Tool::Pnt(b)) > 0.01) {
      continue;
    }
    BRep_Builder builder;
    builder.UpdateVertex(a, 0.01);
    builder.UpdateVertex(b, 0.01);
    builder.UpdateEdge(edge, 0.01);
    ++collapsed_edges;
  }
  CHECK(collapsed_edges == 1);
  const GeometryCheck collapsed = check_geometry(named(loose));
  print("collapsed edge", collapsed);
  CHECK(count_of(collapsed, CheckKind::SmallEdge) == 0);
  const CheckFinding* found = first_of(collapsed, CheckKind::CollapsedEdge);
  CHECK(found != nullptr && found->severity == CheckSeverity::Invalid);
  // A strip 0.004 mm wide: a small face, and its two short edges.
  const TopoDS_Face strip = polygon({gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 0.004, 0), gp_Pnt(0, 0.004, 0)});
  const GeometryCheck sliver = check_geometry(named(strip));
  print("strip", sliver);
  CHECK(count_of(sliver, CheckKind::SmallFace) == 1);
  CHECK(count_of(sliver, CheckKind::SmallEdge) == 2);
  if (const CheckFinding* face = first_of(sliver, CheckKind::SmallFace)) {
    CHECK(face->severity == CheckSeverity::Warning);
    CHECK(face->faces.size() == 1);
    CHECK_NEAR_TOL(face->value, 2.0 * 10.0 * 0.004 / 20.008, 1e-6);
  }
}

void test_crossing_faces() {
  // A bow tie: the face's boundary crosses itself.
  const TopoDS_Face bow = polygon({gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(10, 0, 0), gp_Pnt(0, 10, 0)});
  const GeometryCheck self = check_geometry(named(bow));
  print("bow tie", self);
  // Its edges cross at a point: no gap.
  CHECK(count_of(self, CheckKind::Gap) == 0);
  CHECK(!self.valid);
  const CheckFinding* crossing = first_of(self, CheckKind::SelfIntersectingFace);
  CHECK(crossing != nullptr);
  if (crossing != nullptr) {
    CHECK(crossing->severity == CheckSeverity::Invalid);
    CHECK(crossing->faces.size() == 1);
    CHECK(crossing->detail.find("BRepCheck_SelfIntersectingWire") != std::string::npos);
  }
  // Two squares through each other; their free edges cross at a point
  // (0, 0, -5) and (0, 0, 5), which is no touching along them.
  const TopoDS_Face xz = polygon({gp_Pnt(-5, 0, -5), gp_Pnt(5, 0, -5), gp_Pnt(5, 0, 5), gp_Pnt(-5, 0, 5)});
  const TopoDS_Face yz = polygon({gp_Pnt(0, -5, -5), gp_Pnt(0, 5, -5), gp_Pnt(0, 5, 5), gp_Pnt(0, -5, 5)});
  const Shape cross = named(compound({xz, yz}));
  const BrepFingerprint before = fingerprint(cross.occt());
  const GeometryCheck crossed = check_geometry(cross);
  print("cross", crossed);
  // Their free edges cross at their middles: no gap, no touching.
  CHECK(count_of(crossed, CheckKind::Gap) == 0);
  CHECK(!crossed.intersections_failed);
  const CheckFinding* through = first_of(crossed, CheckKind::IntersectingFaces);
  CHECK(through != nullptr);
  if (through != nullptr) {
    CHECK(through->severity == CheckSeverity::Invalid);
    CHECK(through->faces.size() == 2);
  }
  // Read only.
  CHECK(fingerprint(cross.occt()).same_brep(before));
  GeometryCheckLimits quick;
  quick.intersections = false;
  CHECK(count_of(check_geometry(cross, quick), CheckKind::IntersectingFaces) == 0);
  // Two boxes in each other, not joined.
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, 5), 10.0, 10.0, 10.0).Shape();
  const GeometryCheck boxes = check_geometry(named(compound({a, b})));
  print("boxes", boxes);
  CHECK(boxes.solid);
  CHECK(count_of(boxes, CheckKind::IntersectingFaces) > 0);
}

void test_orientation() {
  const Shape turned = named(open_box(true));
  const GeometryCheck checked = check_geometry(turned);
  print("turned face", checked);
  CHECK(count_of(checked, CheckKind::Orientation) == 1);
  if (const CheckFinding* face = first_of(checked, CheckKind::Orientation)) {
    CHECK(face->severity == CheckSeverity::Invalid);
    CHECK(face->faces.size() == 1);
    TopExp_Explorer first(turned.occt(), TopAbs_FACE);
    CHECK(face->faces.size() == 1 && face->faces.front() == turned.face_index(first.Current()));
  }
  CHECK(count_of(check_geometry(named(open_box(false))), CheckKind::Orientation) == 0);
  // A solid turned inside out: its faces agree with each other, all wrong.
  const TopoDS_Shape inverted = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 10.0, 10.0).Solid().Reversed();
  const GeometryCheck inside_out = check_geometry(named(inverted));
  print("inside out", inside_out);
  CHECK(count_of(inside_out, CheckKind::InsideOut) == 1);
  CHECK(count_of(inside_out, CheckKind::Orientation) == 0);
  if (const CheckFinding* solid = first_of(inside_out, CheckKind::InsideOut)) {
    CHECK(solid->faces.size() == 6);
  }
}

// An affine map that only moves.
Affine moved_by(double x, double y, double z) {
  Affine map;
  map.translation = {x, y, z};
  return map;
}

void test_gaps_between_bodies() {
  // Two squares 0.05 mm apart, each a body of its own: no gap in either
  // alone, one between them when both are checked together.
  const auto square = [](double x0) {
    return std::make_shared<Shape>(
        named(polygon({gp_Pnt(x0, 0, 0), gp_Pnt(x0 + 10, 0, 0), gp_Pnt(x0 + 10, 10, 0), gp_Pnt(x0, 10, 0)})));
  };
  const ShapePtr left = square(0.0);
  const ShapePtr right = square(10.05);
  CHECK(count_of(check_geometry(*left), CheckKind::Gap) == 0);
  CHECK(count_of(check_geometry(*right), CheckKind::Gap) == 0);
  const BrepFingerprint before = fingerprint(right->occt());
  const BodyGaps apart = check_gaps_between({left, right}, {Affine(), Affine()});
  CHECK(apart.found == 1);
  CHECK(apart.gaps.size() == 1);
  CHECK(apart.openings.size() == 2);
  if (apart.gaps.size() == 1) {
    const BodyGap& gap = apart.gaps.front();
    CHECK(gap.sides[0].body == 0 && gap.sides[1].body == 1);
    CHECK_NEAR_TOL(gap.value, 0.05, 1e-6);
    CHECK_NEAR_TOL(gap.largest, 0.05, 1e-6);
    CHECK(std::abs(gap.from.X() - 10.0) < 1e-6 && std::abs(gap.to.X() - 10.05) < 1e-6);
    CHECK(gap.from_in_first.Distance(gap.from) < 1e-9);
    CHECK(std::abs(gap.box[0] - 10.0) < 1e-3 && std::abs(gap.box[3] - 10.05) < 1e-3);
    // Each edge by the opening it lies on in its body and its middle there.
    for (const GapSide& side : gap.sides) {
      CHECK(side.free_edge.opening == 0);
      const Shape& body = side.body == 0 ? *left : *right;
      CHECK(side.free_edge.middle.Distance(gap_middle(body, side.edge)) < 1e-9);
    }
  }
  CHECK(check_gaps_between({left, right}, {Affine(), Affine()}, [] {
          GeometryCheckLimits tight;
          tight.gap = 0.01;
          return tight;
        }()).found == 0);
  // The same squares where placements put them: the left moved 5 mm along
  // X, a copy of the left moved next to it; then a mirror of the right
  // (not a motion a location carries) beside the left at its origin.
  const BodyGaps placed = check_gaps_between({left, left}, {moved_by(5, 0, 0), moved_by(15.05, 0, 0)});
  CHECK(placed.found == 1);
  if (placed.gaps.size() == 1) {
    const BodyGap& gap = placed.gaps.front();
    CHECK_NEAR_TOL(gap.value, 0.05, 1e-6);
    CHECK(std::abs(gap.from.X() - 15.0) < 1e-6 && std::abs(gap.to.X() - 15.05) < 1e-6);
    // In the first body's coordinates: its edge at x = 10.
    CHECK(std::abs(gap.from_in_first.X() - 10.0) < 1e-6 && std::abs(gap.to_in_first.X() - 10.05) < 1e-6);
  }
  Affine mirror;
  mirror.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr far = square(-20.05);
  const BodyGaps mirrored = check_gaps_between({left, far}, {Affine(), mirror});
  CHECK(mirrored.found == 1);
  if (mirrored.gaps.size() == 1) {
    CHECK_NEAR_TOL(mirrored.gaps.front().value, 0.05, 1e-6);
    CHECK(std::abs(mirrored.gaps.front().to.X() - 10.05) < 1e-6);
  }
  // Read only.
  CHECK(fingerprint(right->occt()).same_brep(before));
  bool refused = false;
  try {
    check_gaps_between({left, right}, {Affine()});
  } catch (const std::invalid_argument&) {
    refused = true;
  }
  CHECK(refused);
}

// A face of a surface of degree 2 along u whose three poles lie on a line
// along X, the middle one beyond the last: the surface runs out to x =
// 80/7 (u = 4/7, where its derivative along u vanishes) and folds back
// over itself to x = `back`, 10 mm wide along Y. `lift` raises the last
// pole off the line: the surface then turns back in a tight bend above
// itself instead, which is no fold.
TopoDS_Face folded(double back, double lift) {
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  const gp_Pnt along[3] = {gp_Pnt(0, 0, 0), gp_Pnt(20, 0, lift / 2.0), gp_Pnt(back, 0, lift)};
  for (int i = 1; i <= 3; ++i) {
    poles.SetValue(i, 1, along[i - 1]);
    poles.SetValue(i, 2, along[i - 1].Translated(gp_Vec(0, 10, 0)));
  }
  const occ::handle<Geom_BezierSurface> surface = new Geom_BezierSurface(poles);
  BRepBuilderAPI_MakeFace face(surface, Precision::Confusion());
  CHECK(face.IsDone());
  return face.Face();
}

void test_folded_face() {
  const Shape fold = named(folded(5.0, 0.0));
  const GeometryCheck checked = check_geometry(fold);
  print("folded face", checked);
  const CheckFinding* crossing = first_of(checked, CheckKind::SelfIntersectingFace);
  CHECK(crossing != nullptr);
  if (crossing != nullptr) {
    CHECK(crossing->severity == CheckSeverity::Invalid);
    CHECK(crossing->faces.size() == 1);
    CHECK(crossing->detail.find(kFoldDetail) != std::string::npos);
    // At the fold: x = 40 u (1 - u) + 5 u^2 at u = 4/7.
    CHECK_NEAR_TOL(crossing->at.X(), 560.0 / 49.0, 1e-6);
    CHECK(crossing->at.Y() > 0.0 && crossing->at.Y() < 10.0);
    CHECK(std::abs(crossing->at.Z()) < 1e-9);
  }
  // A tight bend back above itself (a hairpin 0.2 mm high) and smooth
  // curved bodies: no fold.
  const GeometryCheck hairpin = check_geometry(named(folded(0.0, 0.2)));
  print("hairpin", hairpin);
  CHECK(count_of(hairpin, CheckKind::SelfIntersectingFace) == 0);
  for (const TopoDS_Shape& smooth : {BRepPrimAPI_MakeSphere(5.0).Shape(), BRepPrimAPI_MakeTorus(10.0, 3.0).Shape(),
                                     BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape()}) {
    const GeometryCheck round = check_geometry(named(smooth));
    print("smooth", round);
    for (const CheckFinding& finding : round.findings) {
      CHECK(finding.detail.find(kFoldDetail) == std::string::npos);
    }
  }
}

// A source that says yes from its n-th question on; it counts them.
class CheckSource final : public CancelSource {
public:
  explicit CheckSource(long yes_from) : m_yes_from(yes_from) {}

  bool cancel_requested() const noexcept override { return ++m_asked >= m_yes_from; }

  long asked() const { return m_asked.load(); }

private:
  long m_yes_from;
  mutable std::atomic<long> m_asked{0};
};

constexpr long kNever = std::numeric_limits<long>::max();

// Whether `check`, asked to stop at its `yes_from`-th question, throws
// Cancelled, and without going through all the `total` questions.
template <class Check>
bool stops_at(long yes_from, long total, Check&& check) {
  const CheckSource source(yes_from);
  const CancelScope scope(source);
  try {
    check();
  } catch (const Cancelled&) {
    std::printf("cancelled at question %ld of %ld: %ld asked\n", yes_from, total, source.asked());
    return source.asked() < total;
  }
  return false;
}

void test_cancelled() {
  // Sixteen boxes in a grid, each through its neighbours.
  std::vector<TopoDS_Shape> boxes;
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      boxes.push_back(BRepPrimAPI_MakeBox(gp_Pnt(9.0 * i, 9.0 * j, 0.5 * ((3 * i + j) % 4)), 10.0, 10.0, 10.0).Shape());
    }
  }
  const Shape body = named(compound(boxes));
  const BrepFingerprint before = fingerprint(body.occt());
  GeometryCheckLimits quick;
  quick.intersections = false;
  const GeometryCheck plain = check_geometry(body);
  print("sixteen boxes", plain);
  CHECK(count_of(plain, CheckKind::IntersectingFaces) > 0);

  // Asked, never told to stop: the same check.
  const auto asked_by = [&body](const GeometryCheckLimits& limits, GeometryCheck& check) {
    const CheckSource never(kNever);
    const CancelScope scope(never);
    check = check_geometry(body, limits);
    return never.asked();
  };
  GeometryCheck asked;
  GeometryCheck asked_quick;
  const long total = asked_by(GeometryCheckLimits(), asked);
  const long own = asked_by(quick, asked_quick);
  CHECK(asked.counts == plain.counts);
  CHECK(asked.findings.size() == plain.findings.size());
  CHECK(asked.valid == plain.valid);
  // Before each edge measured, and each face's size and folds; and again
  // among the crossing faces.
  std::printf("sixteen boxes: %ld questions, %ld without crossing faces\n", total, own);
  CHECK(own >= body.edge_count() + 2L * body.face_count());
  CHECK(total > own);

  // Told to stop at the start, among the check's own passes and among the
  // crossing faces: stopped there, with nothing returned.
  for (const long yes_from : {1L, own / 4, own / 2, own + (total - own) / 4}) {
    CHECK(stops_at(yes_from, total, [&body] { check_geometry(body); }));
  }
  CHECK(fingerprint(body.occt()).same_brep(before));

  // Two bodies of forty strips each, 0.05 mm apart end to end: within
  // 0.2 mm only the facing ends run alongside each other.
  const auto strips = [](double x0) {
    std::vector<TopoDS_Shape> faces;
    for (int k = 0; k < 40; ++k) {
      const double y = 3.0 * k;
      faces.push_back(
          polygon({gp_Pnt(x0, y, 0), gp_Pnt(x0 + 10, y, 0), gp_Pnt(x0 + 10, y + 1, 0), gp_Pnt(x0, y + 1, 0)}));
    }
    return std::make_shared<Shape>(named(compound(faces)));
  };
  const std::vector<ShapePtr> bodies = {strips(0.0), strips(10.05)};
  const std::vector<Affine> places = {Affine(), Affine()};
  GeometryCheckLimits near_by;
  near_by.gap = 0.2;
  const int found = check_gaps_between(bodies, places, near_by).found;
  CHECK(found == 40);
  long gap_questions = 0;
  {
    const CheckSource never(kNever);
    const CancelScope scope(never);
    CHECK(check_gaps_between(bodies, places, near_by).found == found);
    gap_questions = never.asked();
  }
  CHECK(gap_questions >= 2L * 40 * 4);
  for (const long yes_from : {1L, gap_questions / 4, gap_questions / 2}) {
    CHECK(stops_at(yes_from, gap_questions,
                   [&bodies, &places, &near_by] { check_gaps_between(bodies, places, near_by); }));
  }
}

// A source that says yes a while after the check began or, with
// `from_other_threads`, after another thread than the one that made it first
// asked (the check's passes on this thread are over then and the kernel's
// checker runs; without another thread after ten times the while). It
// remembers when it first said yes.
class TimedSource final : public CancelSource {
public:
  using Clock = mitcad::test_time::WorkClock;

  TimedSource(double after, bool from_other_threads)
      : m_after(after), m_others(from_other_threads), m_maker(std::this_thread::get_id()), m_made(Clock::now()) {}

  bool cancel_requested() const noexcept override {
    const double now = seconds();
    double none = -1.0;
    if (m_others && std::this_thread::get_id() != m_maker) {
      m_begun.compare_exchange_strong(none, now);
    }
    const double begun = m_others ? m_begun.load() : 0.0;
    if (!(begun >= 0.0 && now >= begun + m_after) && !(now >= 10.0 * m_after)) {
      return false;
    }
    none = -1.0;
    m_said.compare_exchange_strong(none, now);
    return true;
  }

  double seconds() const noexcept { return std::chrono::duration<double>(Clock::now() - m_made).count(); }
  // When it first said yes, in seconds() (-1: never).
  double said() const noexcept { return m_said.load(); }

private:
  double m_after;
  bool m_others;
  std::thread::id m_maker;
  Clock::time_point m_made;
  mutable std::atomic<double> m_begun{-1.0};
  mutable std::atomic<double> m_said{-1.0};
};

// `check`, asked to stop as `source` says, throws Cancelled within three
// seconds of its first yes (times the machine's time scale): the kernel asks
// every few milliseconds, the rest is for a busy machine.
template <class Check>
void stops_soon(const char* what, const TimedSource& source, Check&& check) {
  bool cancelled = false;
  {
    const CancelScope scope(source);
    try {
      check();
    } catch (const Cancelled&) {
      cancelled = true;
    }
  }
  const double ended = source.seconds();
  std::printf("%s: %s after %.3f s, told to stop at %.3f s\n", what, cancelled ? "cancelled" : "ran to its end", ended,
              source.said());
  CHECK(cancelled);
  CHECK(source.said() >= 0.0);
  CHECK(mitcad::test_time::within(ended - source.said(), 3.0, std::string(what) + " after the cancel"));
}

// Bodies whose check spends its time inside one step of the kernel, on its
// threads (mitcad#7907: such a step went on after the cancel until it was
// done, on all cores). The check returns soon after it is told to stop, so
// nothing of it computes any longer: the kernel's threads belong to the
// step that returned.
void test_cancel_stops_the_kernel() {
  // OCCT's checker: seven combs (below eight faces the check's own passes
  // use this thread alone) of 1500 slim teeth along the diagonal of the
  // plane's axes, where the box of each long edge meets those of all the
  // others and each pair is intersected. In the world's axes the boxes of
  // two teeth are apart, so that the gaps are found at once.
  std::vector<TopoDS_Shape> combs;
  for (int c = 0; c < 7; ++c) {
    const double z = 10.0 * c;
    BRepBuilderAPI_MakePolygon outline;
    for (int k = 0; k < 1500; ++k) {
      for (const gp_Pnt& p : {gp_Pnt(0.05 * k, 0, z), gp_Pnt(0.05 * k, 200, z), gp_Pnt(0.05 * k + 0.025, 200, z),
                              gp_Pnt(0.05 * k + 0.025, 0, z)}) {
        outline.Add(p);
      }
    }
    outline.Add(gp_Pnt(75, 0, z));
    outline.Add(gp_Pnt(75, -1, z));
    outline.Add(gp_Pnt(0, -1, z));
    outline.Close();
    const gp_Pln plane(gp_Ax3(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1), gp_Dir(1, 1, 0)));
    BRepBuilderAPI_MakeFace face(plane, outline.Wire(), true);
    CHECK(face.IsDone());
    combs.push_back(face.Face());
  }
  const Shape teeth = named(compound(combs));
  GeometryCheckLimits quick;
  quick.intersections = false;
  quick.gap = 0.001;
  stops_soon("the checker of seven combs", TimedSource(0.5, true), [&] { check_geometry(teeth, quick); });

  // The gaps between two bodies: sheets drawn up from two curves with 1500
  // corners each that wind beside each other. The distance of two such edges
  // is searched for between each piece of the one and each of the other.
  const auto sheet = [](double y) {
    constexpr int kAlong = 1500;
    NCollection_Array1<gp_Pnt> poles(1, kAlong);
    NCollection_Array1<double> knots(1, kAlong);
    NCollection_Array1<int> times(1, kAlong);
    for (int i = 0; i < kAlong; ++i) {
      poles(i + 1) = gp_Pnt(0.5 * i, y + std::sin(0.9 * i), std::cos(0.7 * i));
      knots(i + 1) = i;
      times(i + 1) = i == 0 || i == kAlong - 1 ? 2 : 1;
    }
    const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, times, 1);
    const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve).Edge();
    return std::make_shared<Shape>(named(BRepPrimAPI_MakePrism(edge, gp_Vec(0, 0, 5)).Shape()));
  };
  const std::vector<ShapePtr> bodies = {sheet(0.0), sheet(3.0)};
  const std::vector<Affine> places = {Affine(), Affine()};
  GeometryCheckLimits near_by;
  near_by.gap = 2.0;
  stops_soon("the gaps between two winding sheets", TimedSource(0.5, false),
             [&] { check_gaps_between(bodies, places, near_by); });
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(geometry_check) {
  test::guarded("test_clean_bodies", test::test_clean_bodies);
  test::guarded("test_opening_of_a_sheet_and_of_a_solid", test::test_opening_of_a_sheet_and_of_a_solid);
  test::guarded("test_gaps", test::test_gaps);
  test::guarded("test_non_manifold", test::test_non_manifold);
  test::guarded("test_small_and_collapsed_geometry", test::test_small_and_collapsed_geometry);
  test::guarded("test_crossing_faces", test::test_crossing_faces);
  test::guarded("test_orientation", test::test_orientation);
  test::guarded("test_gaps_between_bodies", test::test_gaps_between_bodies);
  test::guarded("test_folded_face", test::test_folded_face);
  test::guarded("test_cancelled", test::test_cancelled); // mitcad#7139
  test::guarded("test_cancel_stops_the_kernel", test::test_cancel_stops_the_kernel); // mitcad#7907
  if (test::failures == 0) {
    std::puts("test_geometry_check: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
