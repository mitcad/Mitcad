// SPDX-License-Identifier: MIT
// The view's lines (mitcad#1633, view/ViewEdges.hpp): a body's edges are
// drawn from detached copies cut finely, whatever the body's size and its
// display meshes; the body's own edges get no 3D polygon (mitcad#1553);
// a highlight of an edge takes the body's copy, so that it lies on the
// polyline the body is drawn with; the same curve gives the same polyline.
// A face without a surface whose edges keep p-curves on it (mitcad#3047)
// leaves all its edges drawn and does not crash the seam check. A body's
// copies are taken from the bodies made before by their curves, and made
// on another thread for the view to take (mitcad#5609).
#include "view/ViewEdges.hpp"
#include "view/ViewTessellation.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <thread>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_BRepSelectionTool.hxx>
#include <BRep_Builder.hxx>
#include <BRep_TFace.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Line.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"

namespace {
int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_edges.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

int polygons3d(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  int count = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    TopLoc_Location location;
    if (!BRep_Tool::Polygon3D(TopoDS::Edge(edges(i)), location).IsNull()) {
      ++count;
    }
  }
  return count;
}

// The fewest segments a quarter turn and the largest sag of the copies'
// polylines on circles.
void circleCuts(const mitcad::ViewEdges& edges, int& circles, double& fewest, double& sag) {
  circles = 0;
  fewest = 1e9;
  sag = 0.0;
  for (const auto& [key, copy] : edges.copies()) {
    TopLoc_Location location;
    const occ::handle<Poly_Polygon3D>& polygon = BRep_Tool::Polygon3D(copy, location);
    CHECK(!polygon.IsNull());
    if (polygon.IsNull()) continue;
    const BRepAdaptor_Curve curve(copy);
    if (curve.GetType() != GeomAbs_Circle) continue;
    const double turn = curve.LastParameter() - curve.FirstParameter();
    ++circles;
    fewest = std::min(fewest, (polygon->NbNodes() - 1) / (turn / (0.5 * kPi)));
    const gp_Circ circle = curve.Circle();
    const NCollection_Array1<gp_Pnt>& nodes = polygon->Nodes();
    for (int i = nodes.Lower(); i < nodes.Upper(); ++i) {
      CHECK(std::abs(nodes(i).Distance(circle.Location()) - circle.Radius()) < 1e-6);
      const gp_Pnt middle((nodes(i).XYZ() + nodes(i + 1).XYZ()) * 0.5);
      sag = std::max(sag, circle.Radius() - middle.Distance(circle.Location()));
    }
  }
}

bool samePolyline(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  TopLoc_Location la;
  TopLoc_Location lb;
  const occ::handle<Poly_Polygon3D>& pa = BRep_Tool::Polygon3D(a, la);
  const occ::handle<Poly_Polygon3D>& pb = BRep_Tool::Polygon3D(b, lb);
  if (pa.IsNull() || pb.IsNull() || pa->NbNodes() != pb->NbNodes()) return false;
  for (int i = 1; i <= pa->NbNodes(); ++i) {
    const gp_Pnt p = pa->Nodes()(i).Transformed(la.Transformation());
    const gp_Pnt q = pb->Nodes()(i).Transformed(lb.Transformation());
    if (p.Distance(q) > 1e-9) return false;
  }
  return true;
}

// A body of 400 mm with a hole edge of 3 mm: its display meshes cut the
// small circle in few pieces (small circles by size, mitcad#879, at the
// body's deviation of 0.5 mm, mitcad#1275); its drawn copies do not.
void fineLinesOfALargeBody() {
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 200), gp::DZ()), 3.0, 400.0).Shape();
  const TopoDS_Shape large = BRepPrimAPI_MakeCylinder(200.0, 10.0).Shape();
  mitcad::io::MeshOptions options = mitcad::viewMeshOptions();
  options.small_circle_segments = mitcad::kViewSmallCircleSegments;
  CHECK(mitcad::io::mesh_in_place(body, options));
  CHECK(mitcad::io::mesh_in_place(large, options));
  // The meshes' polygons on the faces, not 3D polygons.
  CHECK(polygons3d(body) == 0);

  const mitcad::ViewEdges edges(body);
  CHECK(edges.size() == 3); // two circles and the seam
  int circles = 0;
  double fewest = 0.0;
  double sag = 0.0;
  circleCuts(edges, circles, fewest, sag);
  CHECK(circles == 2);
  // At least 90 pieces a turn: 22.5 a quarter.
  CHECK(fewest >= 22.0);
  CHECK(sag <= mitcad::kViewEdgeDeviation + 1e-9);
  // The body's own edges unwritten (mitcad#1553), their polygons on the
  // faces' meshes kept.
  CHECK(polygons3d(body) == 0);
  for (TopExp_Explorer it(body, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    occ::handle<Poly_PolygonOnTriangulation> polygon;
    occ::handle<Poly_Triangulation> triangulation;
    TopLoc_Location location;
    BRep_Tool::PolygonOnTriangulation(edge, polygon, triangulation, location);
    CHECK(!polygon.IsNull());
    // The copy is another edge with no polygon on a triangulation.
    const TopoDS_Edge copy = edges.copyOf(edge);
    CHECK(!copy.IsNull());
    CHECK(copy.TShape() != edge.TShape());
    occ::handle<Poly_PolygonOnTriangulation> copied;
    BRep_Tool::PolygonOnTriangulation(copy, copied, triangulation, location);
    CHECK(copied.IsNull());
  }
  // Drawn: every edge's copy where the body has it, but the side's seam
  // (mitcad#1773).
  int drawn = 0;
  for (TopExp_Explorer it(edges.drawn(), TopAbs_EDGE); it.More(); it.Next()) {
    ++drawn;
    CHECK(edges.copyOf(it.Current()).IsNull()); // copies, not the body's edges
  }
  CHECK(drawn == 2);

  // A large circle is cut by the deviation, finer than the angle.
  const mitcad::ViewEdges largeEdges(large);
  circleCuts(largeEdges, circles, fewest, sag);
  CHECK(circles == 2);
  CHECK(sag <= mitcad::kViewEdgeDeviation + 1e-9);
  CHECK(fewest > 90.0);
}

// A highlight of the body's edge, located as the view places it, takes
// the body's copy; one made without the body's copies cuts the same curve
// into the same polyline.
void highlightsOnTheBodysLines() {
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape();
  const mitcad::ViewEdges edges(body);
  TopoDS_Edge circle;
  for (TopExp_Explorer it(body, TopAbs_EDGE); it.More() && circle.IsNull(); it.Next()) {
    if (BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() == GeomAbs_Circle) {
      circle = TopoDS::Edge(it.Current());
    }
  }
  CHECK(!circle.IsNull());
  if (circle.IsNull()) return;

  const mitcad::ViewEdges highlight(circle.Located(TopLoc_Location()), {&edges});
  CHECK(highlight.size() == 1);
  CHECK(highlight.copyOf(circle).TShape() == edges.copyOf(circle).TShape());
  const auto [both, shared] = highlight.sharedWith(edges);
  CHECK(both == 1);
  CHECK(shared == 1);

  const mitcad::ViewEdges alone(circle);
  CHECK(alone.copyOf(circle).TShape() != edges.copyOf(circle).TShape());
  CHECK(samePolyline(alone.copyOf(circle), edges.copyOf(circle)));
  const auto [aloneBoth, aloneShared] = alone.sharedWith(edges);
  CHECK(aloneBoth == 1);
  CHECK(aloneShared == 0);

  // A placed body: its drawn copies placed as its edges are.
  gp_Trsf move;
  move.SetTranslation(gp_Vec(0, 0, 200));
  const TopoDS_Shape placed = body.Moved(TopLoc_Location(move));
  const mitcad::ViewEdges placedEdges(placed, {&edges});
  CHECK(placedEdges.sharedWith(edges).second == edges.size());
  for (TopExp_Explorer it(placedEdges.drawn(), TopAbs_EDGE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Polygon3D>& polygon = BRep_Tool::Polygon3D(TopoDS::Edge(it.Current()), location);
    CHECK(!polygon.IsNull());
    if (polygon.IsNull()) continue;
    const double z = polygon->Nodes()(1).Transformed(location.Transformation()).Z();
    CHECK(z > 199.0);
  }
}

// A sketch's own curves (mitcad#1586) get their polylines in place: an arc
// 200 mm from the origin cut as a body's edge on the same circle is.
void sketchCurvesCutAsBodyEdges() {
  const gp_Circ circle(gp_Ax2(gp_Pnt(56, 4, 200), gp::DZ()), 4.0);
  const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(circle, 0.0, 0.5 * kPi, true).Value()).Edge();
  CHECK(polygons3d(arc) == 0);
  mitcad::giveViewEdgePolygons(arc);
  CHECK(polygons3d(arc) == 1);
  const mitcad::ViewEdges copy(arc);
  CHECK(samePolyline(arc, copy.copyOf(arc)));
  const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Pnt(20, 24, 200), gp_Pnt(40, 16, 200)).Edge();
  mitcad::giveViewEdgePolygons(line);
  TopLoc_Location location;
  const occ::handle<Poly_Polygon3D>& straight = BRep_Tool::Polygon3D(line, location);
  CHECK(!straight.IsNull() && straight->NbNodes() == 2);
}
// The edges of the body's edge selection that are owned by distinct
// edges.
int pickedEdges(const occ::handle<SelectMgr_Selection>& selection) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> owners;
  for (int i = 0; i < selection->Entities().Length(); ++i) {
    const occ::handle<StdSelect_BRepOwner> owner =
        occ::handle<StdSelect_BRepOwner>::DownCast(selection->Entities().Value(i)->BaseSensitive()->OwnerId());
    if (!owner.IsNull() && owner->HasShape()) {
      owners.Add(owner->Shape());
    }
  }
  return owners.Extent();
}

// Smooth seams (mitcad#1773): a cylinder's side seam is not drawn and not
// picked, its two circles are; a box keeps its 12 edges. The highlight of
// the side face alone leaves its seam out too; one of the whole body
// takes the body's seams.
void smoothSeamsLeftOut() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape();
  const mitcad::ViewEdges edges(cylinder);
  CHECK(edges.size() == 3); // copies of all three, the seam's too
  CHECK(edges.drawnCount() == 2);
  CHECK(edges.seamCount() == 1);
  int drawn = 0;
  int seams = 0;
  for (TopExp_Explorer it(cylinder, TopAbs_EDGE); it.More(); it.Next()) {
    if (edges.smoothSeam(it.Current())) {
      ++seams;
      CHECK(BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() == GeomAbs_Line);
    }
  }
  CHECK(seams == 2); // the seam, twice on its face
  for (TopExp_Explorer it(edges.drawn(), TopAbs_EDGE); it.More(); it.Next()) {
    ++drawn;
    CHECK(BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() == GeomAbs_Circle);
  }
  CHECK(drawn == 2);

  // Picking: the seam's entities dropped, the circles' kept.
  occ::handle<SelectMgr_Selection> selection = new SelectMgr_Selection(2);
  StdSelect_BRepSelectionTool::Load(selection, cylinder, TopAbs_EDGE, 0.01, 0.1, false);
  CHECK(pickedEdges(selection) == 3);
  mitcad::dropSmoothSeams(selection, edges);
  CHECK(pickedEdges(selection) == 2);

  // The side face's highlight alone.
  TopoDS_Shape side;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      side = it.Current();
    }
  }
  CHECK(!side.IsNull());
  const std::vector<const mitcad::ViewEdges*> caches{&edges};
  const mitcad::ViewEdges sideEdges(side, caches);
  CHECK(sideEdges.drawnCount() == 2);
  CHECK(sideEdges.seamCount() == 1);
  const mitcad::ViewEdges whole(cylinder, caches);
  CHECK(whole.seamCount() == 1);
  CHECK(whole.drawnCount() == 2);

  const TopoDS_Shape box = BRepPrimAPI_MakeBox(20.0, 20.0, 10.0).Shape();
  const mitcad::ViewEdges boxEdges(box);
  CHECK(boxEdges.drawnCount() == 12);
  CHECK(boxEdges.seamCount() == 0);
  occ::handle<SelectMgr_Selection> boxSelection = new SelectMgr_Selection(2);
  StdSelect_BRepSelectionTool::Load(boxSelection, box, TopAbs_EDGE, 0.01, 0.1, false);
  mitcad::dropSmoothSeams(boxSelection, boxEdges);
  CHECK(pickedEdges(boxSelection) == 12);
}

// A body with a face whose surface is missing while its edges keep
// p-curves on it, stored on no surface (mitcad#3047, GitHub #1038: the
// view crashed in OCCT's continuity test while showing a Scale preview's
// body): its lines are made, every edge drawn, the seam too (its
// smoothness cannot be worked out), none left out as a smooth seam.
void faceWithoutSurfaceDrawn() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape();
  TopoDS_Face side;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      side = TopoDS::Face(it.Current());
    }
  }
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return;
  }
  const TopoDS_Face forward = TopoDS::Face(side.Oriented(TopAbs_FORWARD));
  struct OnSide {
    TopoDS_Edge edge;
    occ::handle<Geom2d_Curve> pcurve;
    occ::handle<Geom2d_Curve> reversed;
  };
  std::vector<OnSide> edges;
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current().Oriented(TopAbs_FORWARD));
    bool known = false;
    for (const OnSide& on : edges) {
      known = known || on.edge.IsSame(edge);
    }
    if (known || BRep_Tool::Degenerated(edge)) {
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
  occ::down_cast<BRep_TFace>(side.TShape())->Surface(occ::handle<Geom_Surface>());
  BRep_Builder builder;
  for (const OnSide& on : edges) {
    if (on.reversed.IsNull()) {
      builder.UpdateEdge(on.edge, on.pcurve, forward, BRep_Tool::Tolerance(on.edge));
    } else {
      builder.UpdateEdge(on.edge, on.pcurve, on.reversed, forward, BRep_Tool::Tolerance(on.edge));
    }
  }
  TopLoc_Location location;
  CHECK(BRep_Tool::Surface(side, location).IsNull());

  const mitcad::ViewEdges lines(cylinder);
  CHECK(lines.seamCount() == 0);
  CHECK(lines.drawnCount() == 3);
  CHECK(lines.size() == 3);
}

// A body's copies shared with the bodies made before by their curves
// (mitcad#5609): a model's operation works on a copy of its input's
// topology that keeps its curves, so the next state's body has edges of
// its own on the same curves. Its copies are taken from the body before,
// none made; a body on other curves takes none; once the body before is
// let go, nothing is taken from it.
TopoDS_Shape edgesOn(const occ::handle<Geom_Curve>& arc, const occ::handle<Geom_Curve>& line, double length) {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  builder.Add(compound, BRepBuilderAPI_MakeEdge(arc, 0.0, kPi).Edge());
  builder.Add(compound, BRepBuilderAPI_MakeEdge(line, 0.0, length).Edge());
  return compound;
}

TopoDS_Edge firstEdge(const TopoDS_Shape& shape) {
  TopExp_Explorer it(shape, TopAbs_EDGE);
  return it.More() ? TopoDS::Edge(it.Current()) : TopoDS_Edge();
}

void bodyCopiesByCurve() {
  const occ::handle<Geom_Curve> arc = new Geom_Circle(gp_Circ(gp_Ax2(gp_Pnt(500, 0, 0), gp::DZ()), 8.0));
  const occ::handle<Geom_Curve> line = new Geom_Line(gp_Pnt(500, 0, 0), gp::DX());
  // The same curves and ranges in edges of their own, as the model's
  // InputCopy leaves them to the next state's body.
  const TopoDS_Shape body = edgesOn(arc, line, 30.0);
  const TopoDS_Shape next = edgesOn(arc, line, 30.0);
  const TopoDS_Edge arcOfBody = firstEdge(body);
  const TopoDS_Edge arcOfNext = firstEdge(next);
  CHECK(!arcOfBody.IsNull() && !arcOfNext.IsNull());
  if (arcOfBody.IsNull() || arcOfNext.IsNull()) return;
  CHECK(arcOfBody.TShape() != arcOfNext.TShape());

  std::shared_ptr<const mitcad::ViewEdges> before = mitcad::ViewEdges::forBody(body);
  CHECK(before->made() == 2);
  CHECK(before->fromBodies() == 0);
  {
    const std::shared_ptr<const mitcad::ViewEdges> after = mitcad::ViewEdges::forBody(next);
    CHECK(after->size() == 2);
    CHECK(after->made() == 0);
    CHECK(after->fromBodies() == 2);
    CHECK(after->copyOf(arcOfNext).TShape() == before->copyOf(arcOfBody).TShape());
    CHECK(after->drawnCount() == 2);
    CHECK(samePolyline(after->copyOf(arcOfNext), mitcad::ViewEdges(arcOfNext).copyOf(arcOfNext)));
  }
  {
    // Another arc: made; the same line taken.
    const occ::handle<Geom_Curve> otherArc = new Geom_Circle(gp_Circ(gp_Ax2(gp_Pnt(500, 0, 0), gp::DZ()), 9.0));
    const std::shared_ptr<const mitcad::ViewEdges> partly =
        mitcad::ViewEdges::forBody(edgesOn(otherArc, line, 30.0));
    CHECK(partly->made() == 1);
    CHECK(partly->fromBodies() == 1);
    // The line in another range: made; the other arc taken from `partly`.
    const std::shared_ptr<const mitcad::ViewEdges> shorter =
        mitcad::ViewEdges::forBody(edgesOn(otherArc, line, 20.0));
    CHECK(shorter->made() == 1);
    CHECK(shorter->fromBodies() == 1);
  }
  // The constructor takes none by curve.
  CHECK(mitcad::ViewEdges(next).made() == 2);
  // Every body on these curves let go: nothing of them is found.
  before.reset();
  const std::shared_ptr<const mitcad::ViewEdges> alone = mitcad::ViewEdges::forBody(next);
  CHECK(alone->made() == 2);
  CHECK(alone->fromBodies() == 0);
}

// A body's copies made in a model's job (mitcad#5609, prepareEdgeCopies):
// made on another thread, kept until the view takes them, made once.
void bodyCopiesPreparedForTheView() {
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 700, 0), gp::DZ()), 5.0, 20.0).Shape();
  CHECK(!mitcad::ViewEdges::madeForBody(body));
  const mitcad::ViewEdges* made = nullptr;
  std::thread job([&body, &made] {
    const std::shared_ptr<const mitcad::ViewEdges> prepared = mitcad::ViewEdges::prepareForBody(body, nullptr);
    made = prepared.get();
  });
  job.join();
  CHECK(made != nullptr);
  // Kept for the view after the job let go of it, and not made again.
  CHECK(mitcad::ViewEdges::madeForBody(body));
  CHECK(mitcad::ViewEdges::prepareForBody(body, nullptr) == nullptr);
  std::shared_ptr<const mitcad::ViewEdges> taken = mitcad::ViewEdges::takeForBody(body);
  CHECK(taken.get() == made);
  CHECK(taken && taken->size() == 3);
  CHECK(taken && taken->seamCount() == 1);
  // Taken: no longer kept for the view, only by whoever took it.
  taken.reset();
  CHECK(!mitcad::ViewEdges::madeForBody(body));
  CHECK(mitcad::ViewEdges::takeForBody(body) == nullptr);
}

// A body of more edges than its smooth seams are judged one by one
// (mitcad#5649: on all cores): each cylinder's seam left out, every other
// edge drawn, and the steps' times kept for the log.
void manySeamsAndTheirSteps() {
  BRep_Builder builder;
  TopoDS_Compound body;
  builder.MakeCompound(body);
  constexpr int kCylinders = 30;
  for (int i = 0; i < kCylinders; ++i) {
    builder.Add(body,
                BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0 * i, 900, 0), gp::DZ()), 5.0, 10.0).Shape());
  }
  const std::shared_ptr<const mitcad::ViewEdges> edges = mitcad::ViewEdges::forBody(body);
  CHECK(edges->size() == 3 * kCylinders);
  CHECK(edges->seamCount() == kCylinders);
  CHECK(edges->drawnCount() == 2 * kCylinders);
  const mitcad::ViewEdges::Steps& steps = edges->steps();
  // The times kept for the log: 0 each until they are measured.
  CHECK(steps.seams + steps.walk + steps.made + steps.drawn > 0.0);
}

// A large body's picks made on all cores (mitcad#6402) are those OCCT makes
// one by one: the same faces, edges and vertices in the same order, ranked
// alike, but its smooth seams, each owned by the body's object.
void largeBodysPicksOnAllCores() {
  BRep_Builder builder;
  TopoDS_Compound body;
  builder.MakeCompound(body);
  for (int i = 0; i < 420; ++i) {
    builder.Add(body, BRepPrimAPI_MakeBox(gp_Pnt(20.0 * i, 1200, 0), 10.0, 10.0, 5.0).Shape());
  }
  for (int i = 0; i < 10; ++i) {
    builder.Add(body,
                BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0 * i, 1300, 0), gp::DZ()), 5.0, 10.0).Shape());
  }
  const auto edges = std::make_shared<const mitcad::ViewEdges>(body);
  const occ::handle<AIS_Shape> object = new AIS_Shape(body);
  mitcad::setViewTessellation(object->Attributes());
  object->Attributes()->SetAutoTriangulation(false);
  for (const TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    const int mode = AIS_Shape::SelectionMode(type);
    const occ::handle<SelectMgr_Selection> made = new SelectMgr_Selection(mode);
    CHECK(mitcad::partPicksOnAllCores(made, object, mode, edges));
    object->RecomputePrimitives(mode);
    const occ::handle<SelectMgr_Selection> expected = object->Selection(mode);
    mitcad::dropSmoothSeams(expected, *edges);
    mitcad::drawOwnersFrom(expected, edges);
    CHECK(made->Entities().Length() == expected->Entities().Length());
    CHECK(made->Sensitivity() == expected->Sensitivity());
    bool same = made->Entities().Length() == expected->Entities().Length();
    for (int i = 0; same && i < made->Entities().Length(); ++i) {
      const occ::handle<Select3D_SensitiveEntity>& a = made->Entities().Value(i)->BaseSensitive();
      const occ::handle<Select3D_SensitiveEntity>& b = expected->Entities().Value(i)->BaseSensitive();
      const auto ownerA = occ::handle<StdSelect_BRepOwner>::DownCast(a->OwnerId());
      const auto ownerB = occ::handle<StdSelect_BRepOwner>::DownCast(b->OwnerId());
      same = !ownerA.IsNull() && !ownerB.IsNull() && a->DynamicType() == b->DynamicType() &&
             a->NbSubElements() == b->NbSubElements() && ownerA->Shape().IsEqual(ownerB->Shape()) &&
             ownerA->Priority() == ownerB->Priority() &&
             ownerA->ComesFromDecomposition() == ownerB->ComesFromDecomposition() &&
             ownerA->Selectable() == ownerB->Selectable();
    }
    CHECK(same);
  }
  // The whole body, and a small one, are AIS_Shape's.
  CHECK(!mitcad::partPicksOnAllCores(new SelectMgr_Selection(0), object, 0, edges));
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  CHECK(!mitcad::partPicksOnAllCores(new SelectMgr_Selection(4), new AIS_Shape(box), 4,
                                     std::make_shared<const mitcad::ViewEdges>(box)));
}
} // namespace

MITCAD_BUNDLED_TEST(view_edges) {
  fineLinesOfALargeBody();
  highlightsOnTheBodysLines();
  sketchCurvesCutAsBodyEdges();
  smoothSeamsLeftOut();
  faceWithoutSurfaceDrawn();
  bodyCopiesByCurve();
  bodyCopiesPreparedForTheView();
  manySeamsAndTheirSteps();
  largeBodysPicksOnAllCores();
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("view edges: ok\n");
  return 0;
}
