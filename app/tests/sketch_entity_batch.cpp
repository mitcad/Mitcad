// SPDX-License-Identifier: MIT
// A shown sketch's entities (view/SketchEntityBatch.hpp, mitcad#6489): those
// drawn alike share one style, and one that is restyled, the one the others
// took it from too, changes no other; the batches know which entities they
// draw after they are added, moved, taken away and drawn by other batches;
// what a curve and a point draw is taken from their shapes; a whole
// sketch's highlight draws and picks what OCCT's own object does.
#include "view/SketchEntityBatch.hpp"

#include <cstdio>
#include <vector>

#include <AIS_InteractiveContext.hxx>
#include <AIS_Shape.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Poly_Polygon3D.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_IsoAspect.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <Prs3d_ShadingAspect.hxx>
#include <Quantity_Color.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "view/ViewEdges.hpp"

namespace {

using mitcad::SketchEntityBatches;
using mitcad::SketchEntityShape;

int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_entity_batch.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

// Says where the test is, at once (standard error has no buffer): a run on
// Windows once stood still for its whole time limit and had said nothing.
void step(const char* what) { std::fprintf(stderr, "sketch entity batch: %s\n", what); }

occ::handle<SketchEntityShape> curve(double y) {
  return new SketchEntityShape(BRepBuilderAPI_MakeEdge(gp_Pnt(0, y, 0), gp_Pnt(10, y, 0)).Edge());
}

bool drawnIn(const occ::handle<SketchEntityShape>& object, const Quantity_Color& color, double width) {
  const occ::handle<Graphic3d_AspectLine3d>& line = object->Attributes()->WireAspect()->Aspect();
  Quantity_Color own;
  object->Color(own);
  return object->HasColor() && own.IsEqual(color) && line->Color().IsEqual(color) &&
         static_cast<double>(line->Width()) == width && object->Width() == width;
}

// Whether two objects have any aspect that a change in place would change
// for both.
bool shareAny(const occ::handle<SketchEntityShape>& a, const occ::handle<SketchEntityShape>& b) {
  const occ::handle<Prs3d_Drawer>& one = a->Attributes();
  const occ::handle<Prs3d_Drawer>& other = b->Attributes();
  return one->WireAspect()->Aspect() == other->WireAspect()->Aspect() ||
         one->LineAspect()->Aspect() == other->LineAspect()->Aspect() ||
         one->SeenLineAspect()->Aspect() == other->SeenLineAspect()->Aspect() ||
         one->HiddenLineAspect()->Aspect() == other->HiddenLineAspect()->Aspect() ||
         one->FreeBoundaryAspect()->Aspect() == other->FreeBoundaryAspect()->Aspect() ||
         one->UnFreeBoundaryAspect()->Aspect() == other->UnFreeBoundaryAspect()->Aspect() ||
         one->FaceBoundaryAspect()->Aspect() == other->FaceBoundaryAspect()->Aspect() ||
         one->UIsoAspect()->Aspect() == other->UIsoAspect()->Aspect() ||
         one->VIsoAspect()->Aspect() == other->VIsoAspect()->Aspect() ||
         one->ShadingAspect()->Aspect() == other->ShadingAspect()->Aspect() ||
         one->PointAspect()->Aspect() == other->PointAspect()->Aspect();
}

void restyledAlone() {
  const Quantity_Color red(Quantity_NOC_RED);
  const Quantity_Color blue(Quantity_NOC_BLUE1);
  const occ::handle<SketchEntityShape> first = curve(0);
  const occ::handle<SketchEntityShape> second = curve(1);
  const occ::handle<SketchEntityShape> third = curve(2);
  first->SetColor(red);
  first->SetWidth(3.0);
  CHECK(!first->sharesStyle());
  second->shareStyle(first);
  third->shareStyle(first);
  CHECK(first->sharesStyle() && second->sharesStyle() && third->sharesStyle());
  CHECK(drawnIn(second, red, 3.0) && drawnIn(third, red, 3.0));
  CHECK(second->Attributes()->WireAspect() == first->Attributes()->WireAspect());
  CHECK(second->Attributes()->PointAspect() == first->Attributes()->PointAspect());

  // One of those that took it.
  second->SetColor(blue);
  CHECK(!second->sharesStyle());
  CHECK(drawnIn(second, blue, 3.0)); // the width it had
  CHECK(drawnIn(first, red, 3.0) && drawnIn(third, red, 3.0));
  CHECK(!shareAny(second, first));

  // The one it was taken from, by its width alone.
  first->SetWidth(5.0);
  CHECK(!first->sharesStyle());
  CHECK(drawnIn(first, red, 5.0));
  CHECK(drawnIn(third, red, 3.0));
  CHECK(!shareAny(first, third));

  // With itself: nothing changes.
  first->shareStyle(first);
  CHECK(!first->sharesStyle());
}

void drawnByTheirBatches() {
  const occ::handle<SketchEntityShape> kept = curve(0);
  const occ::handle<SketchEntityShape> moved = curve(1);
  const occ::handle<AIS_Shape> stranger = new AIS_Shape(kept->Shape());
  {
    SketchEntityBatches batches{occ::handle<AIS_InteractiveContext>()};
    batches.add(kept, Graphic3d_ZLayerId_Top);
    batches.add(moved, Graphic3d_ZLayerId_Top);
    CHECK(batches.members() == 2 && batches.objects() == 1);
    CHECK(kept->batches() == &batches && moved->batches() == &batches);
    batches.add(kept, Graphic3d_ZLayerId_Top); // once
    CHECK(batches.members() == 2 && batches.objects() == 1);
    batches.add(moved, Graphic3d_ZLayerId_Topmost); // to another layer
    CHECK(batches.members() == 2 && batches.objects() == 2);
    batches.remove(moved.get());
    CHECK(batches.members() == 1 && moved->batches() == nullptr);
    batches.remove(moved.get()); // no longer there
    batches.remove(stranger.get());
    batches.changed(stranger.get());
    batches.remove(nullptr);
    CHECK(batches.members() == 1);

    SketchEntityBatches others{occ::handle<AIS_InteractiveContext>()};
    others.add(moved, Graphic3d_ZLayerId_Top);
    batches.remove(moved.get()); // the others' now
    CHECK(others.members() == 1 && moved->batches() == &others);
    others.add(kept, Graphic3d_ZLayerId_Top);
    CHECK(others.members() == 2 && batches.members() == 0 && kept->batches() == &others);
    others.release();
    CHECK(others.members() == 0 && others.objects() == 0);
    CHECK(kept->batches() == nullptr && moved->batches() == nullptr);
    batches.add(kept, Graphic3d_ZLayerId_Top);
    batches.setShown(false); // set aside (mitcad#6402): it keeps its members
    CHECK(kept->batches() == &batches && batches.members() == 1);
    batches.removeAll();
    CHECK(batches.members() == 0 && batches.objects() == 0 && kept->batches() == nullptr);
    batches.add(kept, Graphic3d_ZLayerId_Top);
    CHECK(kept->batches() == &batches);
  }
  CHECK(kept->batches() == nullptr); // it outlives them
  kept->redraw();
}

void whatTheyDraw() {
  const occ::handle<SketchEntityShape> line = curve(4);
  CHECK(line->stale());
  line->prepare();
  CHECK(!line->stale());
  const std::vector<gp_Pnt>& segments = line->drawnSegments();
  CHECK(segments.size() >= 2 && segments.size() % 2 == 0);
  if (!segments.empty()) {
    CHECK(segments.front().Distance(gp_Pnt(0, 4, 0)) < 1.0e-9);
    CHECK(segments.back().Distance(gp_Pnt(10, 4, 0)) < 1.0e-9);
  }
  CHECK(line->drawnPoints().empty());

  const occ::handle<SketchEntityShape> point =
      new SketchEntityShape(BRepBuilderAPI_MakeVertex(gp_Pnt(1, 2, 3)).Vertex());
  point->prepare();
  CHECK(point->drawnSegments().empty());
  CHECK(point->drawnPoints().size() == 1 && point->drawnPoints().front().Distance(gp_Pnt(1, 2, 3)) < 1.0e-9);
}

// The picks of an object's whole shape, as its display makes them.
occ::handle<SelectMgr_Selection> wholePicks(const occ::handle<AIS_Shape>& object) {
  object->Attributes()->SetLink(new Prs3d_Drawer());
  object->Attributes()->SetAutoTriangulation(false);
  object->RecomputePrimitives(0);
  return object->Selection(0);
}

int polylinePoints(const TopoDS_Edge& edge) {
  TopLoc_Location location;
  const occ::handle<Poly_Polygon3D> polygon = BRep_Tool::Polygon3D(edge, location);
  return polygon.IsNull() ? 0 : polygon->NbNodes();
}

void wholeSketch() {
  const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)).Edge();
  const TopoDS_Edge arc =
      BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(5, 5, 0), gp::DZ()), 3.0), 0.0, 2.0).Edge();
  mitcad::giveViewEdgePolygons(std::vector<TopoDS_Shape>{line, arc});
  CHECK(polylinePoints(line) == 2 && polylinePoints(arc) > 10);
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(0, 0, 7)); // as a component's occurrence places it
  // Curves and points mixed, more than one task's.
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  int curves = 0;
  int points = 0;
  std::size_t vertices = 0;
  for (int i = 0; i < 700; ++i) {
    gp_Trsf place;
    place.SetTranslation(gp_Vec(0, 20.0 * i, 0));
    if (i % 3 == 0) {
      builder.Add(compound, BRepBuilderAPI_MakeVertex(gp_Pnt(i, 1, 2)).Vertex());
      ++points;
      continue;
    }
    const TopoDS_Edge& edge = i % 3 == 1 ? line : arc;
    builder.Add(compound, edge.Moved(TopLoc_Location(place)));
    vertices += 2 * static_cast<std::size_t>(polylinePoints(edge) - 1);
    ++curves;
  }
  const TopoDS_Shape sketch = compound.Moved(TopLoc_Location(aside));

  step("a whole sketch: its parts looked at with helping threads");
  const occ::handle<mitcad::WholeSketchShape> whole = new mitcad::WholeSketchShape(sketch);
  CHECK(whole->loose());
  std::vector<gp_Pnt> segments;
  std::vector<gp_Pnt> markers;
  step("a whole sketch: what it draws");
  CHECK(whole->drawn(segments, markers));
  CHECK(segments.size() == vertices);
  CHECK(markers.size() == static_cast<std::size_t>(points));
  if (!segments.empty() && !markers.empty()) {
    CHECK(segments.front().Distance(gp_Pnt(0, 20, 7)) < 1.0e-9); // the second part, a line
    CHECK(markers.front().Distance(gp_Pnt(0, 1, 9)) < 1.0e-9);
  }

  // The same picks in the same order as OCCT's own object's, one owner.
  const occ::handle<AIS_Shape> plain = new AIS_Shape(sketch);
  step("a whole sketch: its picks");
  const occ::handle<SelectMgr_Selection> own = wholePicks(whole);
  step("a whole sketch: OCCT's own picks");
  const occ::handle<SelectMgr_Selection> expected = wholePicks(plain);
  CHECK(!own.IsNull() && !expected.IsNull());
  if (own.IsNull() || expected.IsNull()) {
    return;
  }
  CHECK(expected->Entities().Length() == curves + points);
  CHECK(own->Entities().Length() == expected->Entities().Length());
  CHECK(own->Sensitivity() == expected->Sensitivity());
  std::vector<occ::handle<Select3D_SensitiveEntity>> made;
  for (const occ::handle<SelectMgr_SensitiveEntity>& entity : own->Entities()) {
    made.push_back(entity->BaseSensitive());
  }
  std::size_t at = 0;
  bool same = true;
  bool oneOwner = true;
  for (const occ::handle<SelectMgr_SensitiveEntity>& entity : expected->Entities()) {
    if (at >= made.size()) {
      break;
    }
    const occ::handle<Select3D_SensitiveEntity>& one = made[at++];
    const occ::handle<Select3D_SensitiveEntity>& other = entity->BaseSensitive();
    same = same && one->DynamicType() == other->DynamicType() && one->NbSubElements() == other->NbSubElements() &&
           one->CenterOfGeometry().Distance(other->CenterOfGeometry()) < 1.0e-9 && !one->OwnerId().IsNull() &&
           one->OwnerId()->Priority() == other->OwnerId()->Priority();
    oneOwner = oneOwner && one->OwnerId() == made.front()->OwnerId();
  }
  CHECK(same);
  CHECK(oneOwner);
  if (!made.empty() && !made.front()->OwnerId().IsNull()) {
    CHECK(made.front()->OwnerId()->Selectable().get() == whole.get());
  }

  // Anything else is left to OCCT's own object: a text's outline, a curve
  // without its polyline, one curve alone.
  TopoDS_Compound text;
  builder.MakeCompound(text);
  builder.Add(text, line);
  TopoDS_Compound withText;
  builder.MakeCompound(withText);
  builder.Add(withText, line);
  builder.Add(withText, text);
  CHECK(!occ::handle<mitcad::WholeSketchShape>(new mitcad::WholeSketchShape(withText))->loose());
  TopoDS_Compound bare;
  builder.MakeCompound(bare);
  builder.Add(bare, BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0)).Edge());
  CHECK(!occ::handle<mitcad::WholeSketchShape>(new mitcad::WholeSketchShape(bare))->loose());
  CHECK(!occ::handle<mitcad::WholeSketchShape>(new mitcad::WholeSketchShape(line))->loose());
}

} // namespace

MITCAD_BUNDLED_TEST(sketch_entity_batch) {
  step("styles");
  restyledAlone();
  step("batches");
  drawnByTheirBatches();
  step("what they draw");
  whatTheyDraw();
  step("a whole sketch: made");
  wholeSketch();
  step("ended; the program's own end is next");
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("sketch entity batches: ok\n");
  return 0;
}
