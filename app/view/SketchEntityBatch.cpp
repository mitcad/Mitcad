// SPDX-License-Identifier: MIT
#include "view/SketchEntityBatch.hpp"

#include <algorithm>
#include <atomic>
#include <limits>
#include <tuple>

#include <AIS_DisplayMode.hxx>
#include <BRep_Tool.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_Group.hxx>
#include <NCollection_IndexedMap.hxx>
#include <OSD_Parallel.hxx>
#include <Poly_Polygon3D.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_IsoAspect.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <Prs3d_ShadingAspect.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <Standard_Failure.hxx>
#include <StdPrs_WFShape.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_BRepSelectionTool.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>

#include "framework/SharedLoop.hpp"
#include "view/HiddenEdgeLines.hpp"

namespace mitcad {

namespace {

// Appends a polyline's segments, none without length (a wide line's quad
// needs a direction).
void appendSegments(const std::vector<gp_Pnt>& line, std::vector<gp_Pnt>& segments) {
  if (line.size() > 1) {
    segments.reserve(segments.size() + 2 * (line.size() - 1));
  }
  for (std::size_t i = 1; i < line.size(); ++i) {
    if (line[i - 1].SquareDistance(line[i]) > 0.0) {
      segments.push_back(line[i - 1]);
      segments.push_back(line[i]);
    }
  }
}

// A line aspect of an object's own, as the one it shared (null for none).
occ::handle<Prs3d_LineAspect> ownLine(const occ::handle<Prs3d_LineAspect>& shared) {
  if (shared.IsNull()) {
    return occ::handle<Prs3d_LineAspect>();
  }
  return new Prs3d_LineAspect(
      occ::handle<Graphic3d_AspectLine3d>(new Graphic3d_AspectLine3d(*shared->Aspect())));
}

occ::handle<Prs3d_IsoAspect> ownIso(const occ::handle<Prs3d_IsoAspect>& shared) {
  if (shared.IsNull()) {
    return occ::handle<Prs3d_IsoAspect>();
  }
  occ::handle<Prs3d_IsoAspect> own =
      new Prs3d_IsoAspect(shared->Aspect()->Color(), Aspect_TOL_SOLID, 1.0, shared->Number());
  *own->Aspect() = *shared->Aspect();
  return own;
}

// Calls task(block, from, to) for each block of a whole sketch's parts, with
// threads that help (sharedLoop). False when one failed (its exception stays
// in its task).
template <typename Task>
bool inBlocks(std::size_t size, std::size_t block, const Task& task) {
  std::atomic<bool> made{true};
  sharedLoop(size, block, [&made, &task, block](std::size_t from, std::size_t to) {
    try {
      task(from / block, from, to);
    } catch (const Standard_Failure&) {
      made = false;
    }
  });
  return made;
}

constexpr std::size_t kPartsBlock = 256;

// The numbers StdSelect_BRepSelectionTool::Load gives ComputeSensitive for
// curves without a polyline, which a whole sketch's all have.
constexpr int kPointsOnEdge = 9;
constexpr double kMaxParameter = 500.0;

// Whether AIS_Shape would draw and pick the curve by its 3D polygon alone:
// it has one, no polygon on a mesh, and no point inside it.
bool drawnByItsPolyline(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  TopLoc_Location location;
  const occ::handle<Poly_Polygon3D> polygon = BRep_Tool::Polygon3D(edge, location);
  if (polygon.IsNull() || polygon->NbNodes() < 2) {
    return false;
  }
  occ::handle<Poly_PolygonOnTriangulation> onMesh;
  occ::handle<Poly_Triangulation> mesh;
  BRep_Tool::PolygonOnTriangulation(edge, onMesh, mesh, location);
  if (!onMesh.IsNull()) {
    return false;
  }
  for (TopoDS_Iterator it(edge, false, true); it.More(); it.Next()) {
    if (it.Value().Orientation() == TopAbs_INTERNAL) {
      return false;
    }
  }
  return true;
}

} // namespace

// ---------------------------------------------------------------------------
// SketchEntityShape

SketchEntityShape::SketchEntityShape(const TopoDS_Shape& shape) : AIS_Shape(shape) {}

void SketchEntityShape::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                                const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode == kBatchedMode) {
    // Nothing of its own: its batch takes what it draws (prepare()) at its
    // next update and draws it. Displayed without a presentation
    // (displayWithoutPresentation): its highlights have theirs from now on.
    if (presentation.IsNull()) {
      myHasOwnPresentations = true;
    }
    redraw();
    return;
  }
  AIS_Shape::Compute(manager, presentation, mode);
}

void SketchEntityShape::BoundingBox(Bnd_Box& box) {
  if (Attributes()->DisplayMode() != kBatchedMode) {
    AIS_Shape::BoundingBox(box);
    return;
  }
  box = AIS_Shape::BoundingBox(); // the shape's, kept while it stays
}

void SketchEntityShape::shareStyle(const occ::handle<SketchEntityShape>& styled) {
  if (styled.IsNull() || styled.get() == this) {
    return;
  }
  // What AIS_Shape's SetColor and SetWidth give an object (every aspect its
  // drawer then has of its own), taken from the other's drawer.
  const occ::handle<Prs3d_Drawer>& from = styled->Attributes();
  const occ::handle<Prs3d_Drawer>& own = Attributes();
  own->SetUIsoAspect(from->UIsoAspect());
  own->SetVIsoAspect(from->VIsoAspect());
  own->SetWireAspect(from->WireAspect());
  own->SetLineAspect(from->LineAspect());
  own->SetSeenLineAspect(from->SeenLineAspect());
  own->SetHiddenLineAspect(from->HiddenLineAspect());
  own->SetFreeBoundaryAspect(from->FreeBoundaryAspect());
  own->SetUnFreeBoundaryAspect(from->UnFreeBoundaryAspect());
  own->SetFaceBoundaryAspect(from->FaceBoundaryAspect());
  own->SetShadingAspect(from->ShadingAspect());
  own->SetPointAspect(from->PointAspect());
  own->SetColor(from->Color());
  hasOwnColor = styled->HasColor();
  myOwnWidth = static_cast<float>(styled->Width());
  m_sharesStyle = true;
  styled->m_sharesStyle = true;
}

void SketchEntityShape::ownStyle() {
  if (!m_sharesStyle) {
    return;
  }
  m_sharesStyle = false;
  const occ::handle<Prs3d_Drawer>& drawer = Attributes();
  drawer->SetUIsoAspect(ownIso(drawer->UIsoAspect()));
  drawer->SetVIsoAspect(ownIso(drawer->VIsoAspect()));
  drawer->SetWireAspect(ownLine(drawer->WireAspect()));
  drawer->SetLineAspect(ownLine(drawer->LineAspect()));
  drawer->SetSeenLineAspect(ownLine(drawer->SeenLineAspect()));
  drawer->SetHiddenLineAspect(ownLine(drawer->HiddenLineAspect()));
  drawer->SetFreeBoundaryAspect(ownLine(drawer->FreeBoundaryAspect()));
  drawer->SetUnFreeBoundaryAspect(ownLine(drawer->UnFreeBoundaryAspect()));
  drawer->SetFaceBoundaryAspect(ownLine(drawer->FaceBoundaryAspect()));
  if (const occ::handle<Prs3d_ShadingAspect> shared = drawer->ShadingAspect(); !shared.IsNull()) {
    occ::handle<Prs3d_ShadingAspect> own = new Prs3d_ShadingAspect();
    *own->Aspect() = *shared->Aspect();
    drawer->SetShadingAspect(own);
  }
  if (const occ::handle<Prs3d_PointAspect> shared = drawer->PointAspect(); !shared.IsNull()) {
    drawer->SetPointAspect(new Prs3d_PointAspect(
        occ::handle<Graphic3d_AspectMarker3d>(new Graphic3d_AspectMarker3d(*shared->Aspect()))));
  }
}

void SketchEntityShape::SetColor(const Quantity_Color& color) {
  ownStyle(); // AIS_Shape changes the aspects in place
  AIS_Shape::SetColor(color);
}

void SketchEntityShape::SetWidth(const double width) {
  ownStyle();
  AIS_Shape::SetWidth(width);
}

void SketchEntityShape::redraw() {
  m_stale = true;
  if (m_batches != nullptr) {
    m_batches->changed(this);
  }
}

void SketchEntityShape::prepare() {
  m_stale = false;
  m_segments.clear();
  m_points.clear();
  try {
    computeSegments(m_segments);
    // The free vertices, as AIS_Shape's wireframe draws them (a sketch
    // point's marker). An edge or a wire has none: its vertices lie on it.
    const TopoDS_Shape& shape = Shape();
    if (shape.IsNull() || shape.ShapeType() == TopAbs_EDGE || shape.ShapeType() == TopAbs_WIRE) {
      return;
    }
    const occ::handle<Graphic3d_ArrayOfPoints> points =
        StdPrs_WFShape::AddVertexes(shape, Attributes()->VertexDrawMode());
    if (!points.IsNull()) {
      m_points.reserve(static_cast<std::size_t>(points->VertexNumber()));
      for (int i = 1; i <= points->VertexNumber(); ++i) {
        m_points.push_back(points->Vertice(i));
      }
    }
  } catch (const Standard_Failure&) {
    // Nothing drawn for it, as AIS_Shape's presentation draws nothing for a
    // shape it cannot compute.
    m_segments.clear();
    m_points.clear();
  }
}

void SketchEntityShape::computeSegments(std::vector<gp_Pnt>& segments) {
  // Each edge's polyline once, as AIS_Shape's wireframe draws it: the 3D
  // polygon the view gave it (giveViewEdgePolygons), else its cut.
  const TopoDS_Shape& shape = Shape();
  if (shape.IsNull()) {
    return;
  }
  if (shape.ShapeType() == TopAbs_EDGE) {
    appendSegments(edgePolyline(TopoDS::Edge(shape)), segments); // nearly every curve: no map for one edge
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    appendSegments(edgePolyline(TopoDS::Edge(edges(i))), segments);
  }
}

// ---------------------------------------------------------------------------
// WholeSketchShape

WholeSketchShape::WholeSketchShape(const TopoDS_Shape& shape) : AIS_Shape(shape) {
  if (shape.IsNull() || shape.ShapeType() != TopAbs_COMPOUND) {
    return;
  }
  std::vector<TopoDS_Shape> curves;
  for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
    const TopoDS_Shape& part = it.Value();
    if (part.ShapeType() == TopAbs_VERTEX) {
      m_parts.push_back(part);
    } else if (part.ShapeType() == TopAbs_EDGE) {
      curves.push_back(part);
    } else {
      m_parts.clear();
      return;
    }
  }
  std::atomic<bool> plain{true};
  const bool looked = inBlocks(curves.size(), kPartsBlock,
                               [&curves, &plain](std::size_t, std::size_t from, std::size_t to) {
                                 for (std::size_t at = from; at < to && plain; ++at) {
                                   if (!drawnByItsPolyline(TopoDS::Edge(curves[at]))) {
                                     plain = false;
                                   }
                                 }
                               });
  if (!looked || !plain || curves.empty()) {
    m_parts.clear();
    return;
  }
  m_pointCount = m_parts.size();
  m_parts.insert(m_parts.end(), curves.begin(), curves.end());
  m_loose = true;
}

bool WholeSketchShape::drawn(std::vector<gp_Pnt>& segments, std::vector<gp_Pnt>& points) const {
  segments.clear();
  points.clear();
  if (!m_loose) {
    return false;
  }
  const std::size_t curves = m_parts.size() - m_pointCount;
  std::vector<std::vector<gp_Pnt>> made((curves + kPartsBlock - 1) / kPartsBlock);
  if (!inBlocks(curves, kPartsBlock, [this, &made](std::size_t block, std::size_t from, std::size_t to) {
        std::vector<gp_Pnt>& own = made[block];
        for (std::size_t at = from; at < to; ++at) {
          const std::vector<gp_Pnt> line = edgePolyline(TopoDS::Edge(m_parts[m_pointCount + at]));
          for (std::size_t i = 1; i < line.size(); ++i) {
            if (line[i - 1].SquareDistance(line[i]) > 0.0) {
              own.push_back(line[i - 1]);
              own.push_back(line[i]);
            }
          }
        }
      })) {
    return false;
  }
  std::size_t vertices = 0;
  for (const std::vector<gp_Pnt>& own : made) {
    vertices += own.size();
  }
  segments.reserve(vertices);
  for (const std::vector<gp_Pnt>& own : made) {
    segments.insert(segments.end(), own.begin(), own.end());
  }
  points.reserve(m_pointCount);
  for (std::size_t at = 0; at < m_pointCount; ++at) {
    points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(m_parts[at])));
  }
  return true;
}

void WholeSketchShape::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                               const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  const occ::handle<Prs3d_Drawer>& drawer = Attributes();
  std::vector<gp_Pnt> segments;
  std::vector<gp_Pnt> points;
  constexpr std::size_t most = static_cast<std::size_t>(std::numeric_limits<int>::max());
  if (mode != AIS_WireFrame || !m_loose || IsInfinite() || drawer->IsAutoTriangulation() || !drawer->WireDraw() ||
      drawer->VertexDrawMode() == Prs3d_VDM_All || !drawn(segments, points) || segments.size() > most ||
      points.size() > most) {
    AIS_Shape::Compute(manager, presentation, mode);
    return;
  }
  // As StdPrs_WFShape::Add draws loose edges and vertices: the lines in one
  // group, then the points in another.
  if (!segments.empty()) {
    const occ::handle<Graphic3d_ArrayOfSegments> lines =
        new Graphic3d_ArrayOfSegments(static_cast<int>(segments.size()));
    for (const gp_Pnt& point : segments) {
      lines->AddVertex(point);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->WireAspect()->Aspect());
    group->AddPrimitiveArray(lines);
  }
  if (!points.empty()) {
    const occ::handle<Graphic3d_ArrayOfPoints> markers = new Graphic3d_ArrayOfPoints(static_cast<int>(points.size()));
    for (const gp_Pnt& point : points) {
      markers->AddVertex(point);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->PointAspect()->Aspect());
    group->AddPrimitiveArray(markers);
  }
  presentation->ReCompute(); // as AIS_Shape's ends
}

void WholeSketchShape::ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) {
  const occ::handle<Prs3d_Drawer>& drawer = Attributes();
  if (mode != 0 || !m_loose || drawer->IsAutoTriangulation()) {
    AIS_Shape::ComputeSelection(selection, mode);
    return;
  }
  // As StdSelect_BRepSelectionTool::Load picks a compound: one owner, each
  // vertex and then each edge by ComputeSensitive. Each task adds to a
  // selection of its own; the picks are put into this one in order.
  const occ::handle<StdSelect_BRepOwner> owner =
      new StdSelect_BRepOwner(Shape(), StdSelect_BRepSelectionTool::GetStandardPriority(Shape(), TopAbs_SHAPE));
  const double deflection = drawer->MaximalChordialDeviation();
  const double angle = drawer->DeviationAngle();
  std::vector<std::vector<occ::handle<Select3D_SensitiveEntity>>> made((m_parts.size() + kPartsBlock - 1) /
                                                                       kPartsBlock);
  const bool all = inBlocks(
      m_parts.size(), kPartsBlock,
      [this, &made, &owner, deflection, angle](std::size_t block, std::size_t from, std::size_t to) {
        const occ::handle<SelectMgr_Selection> own = new SelectMgr_Selection(0);
        for (std::size_t at = from; at < to; ++at) {
          StdSelect_BRepSelectionTool::ComputeSensitive(m_parts[at], owner, own, deflection, angle, kPointsOnEdge,
                                                        kMaxParameter, false);
        }
        made[block].reserve(to - from);
        for (const occ::handle<SelectMgr_SensitiveEntity>& entity : own->Entities()) {
          made[block].push_back(entity->BaseSensitive());
        }
        own->ChangeEntities().Clear(); // a selection's end takes the owner from the picks it still has
      });
  if (!all) {
    AIS_Shape::ComputeSelection(selection, mode);
    return;
  }
  for (const std::vector<occ::handle<Select3D_SensitiveEntity>>& own : made) {
    for (const occ::handle<Select3D_SensitiveEntity>& sensitive : own) {
      selection->Add(sensitive);
    }
  }
  owner->SetSelectable(this);
}

// ---------------------------------------------------------------------------
// SketchEntityBatch

void SketchEntityBatch::build() {
  m_built = groups();
  m_hasBuilt = true;
}

void SketchEntityBatch::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                                const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode != 0) {
    return;
  }
  // The groups build() made on all cores (mitcad#5392), taken once; else
  // made here, as before.
  std::vector<Group> made;
  if (m_hasBuilt) {
    made = std::move(m_built);
    m_built.clear();
    m_hasBuilt = false;
  } else {
    made = groups();
  }
  for (const Group& group : made) {
    const occ::handle<Graphic3d_Group> drawn = presentation->NewGroup();
    drawn->SetGroupPrimitivesAspect(group.aspect);
    drawn->AddPrimitiveArray(group.array);
  }
}

std::vector<SketchEntityBatch::Group> SketchEntityBatch::groups() const {
  // The groups by look, in the order of their keys; each member's lines
  // and points in the members' order.
  using LineKey = std::tuple<double, double, double, float, float, int, int, float>;
  using MarkerKey = std::tuple<const void*, int, float, double, double, double, float>;
  struct Lines {
    occ::handle<Graphic3d_AspectLine3d> aspect;
    std::size_t vertices = 0;
    std::vector<const SketchEntityShape*> from;
  };
  struct Markers {
    occ::handle<Graphic3d_AspectMarker3d> aspect;
    std::size_t vertices = 0;
    std::vector<const SketchEntityShape*> from;
  };
  std::map<LineKey, Lines> lines;
  std::map<MarkerKey, Markers> markers;
  // Members after each other mostly share their aspects (shareStyle,
  // mitcad#6489): the group found for the last one's is theirs too.
  const Graphic3d_AspectLine3d* lastLine = nullptr;
  Lines* lastLines = nullptr;
  const Graphic3d_AspectMarker3d* lastMarker = nullptr;
  Markers* lastMarkers = nullptr;
  for (const occ::handle<SketchEntityShape>& member : members) {
    if (member.IsNull() || member->DisplayStatus() == PrsMgr_DisplayStatus_Erased) {
      continue;
    }
    const occ::handle<Prs3d_Drawer>& drawer = member->Attributes();
    if (!member->drawnSegments().empty() && !drawer->WireAspect().IsNull() &&
        !drawer->WireAspect()->Aspect().IsNull()) {
      const occ::handle<Graphic3d_AspectLine3d>& aspect = drawer->WireAspect()->Aspect();
      if (aspect.get() != lastLine) {
        const Quantity_ColorRGBA& color = aspect->ColorRGBA();
        const LineKey key{color.GetRGB().Red(),
                          color.GetRGB().Green(),
                          color.GetRGB().Blue(),
                          color.Alpha(),
                          aspect->LineWidth(),
                          static_cast<int>(aspect->LineType()),
                          static_cast<int>(aspect->AlphaMode()),
                          aspect->AlphaCutoff()};
        lastLine = aspect.get();
        lastLines = &lines[key];
      }
      Lines& group = *lastLines;
      if (group.aspect.IsNull()) {
        // A copy: the member's own may be changed in place before this
        // batch is computed again.
        group.aspect = new Graphic3d_AspectLine3d(*aspect);
      }
      group.vertices += member->drawnSegments().size();
      group.from.push_back(member.get());
    }
    if (!member->drawnPoints().empty() && !drawer->PointAspect().IsNull() &&
        !drawer->PointAspect()->Aspect().IsNull()) {
      const occ::handle<Graphic3d_AspectMarker3d>& aspect = drawer->PointAspect()->Aspect();
      if (aspect.get() != lastMarker) {
        const Quantity_ColorRGBA& color = aspect->ColorRGBA();
        const MarkerKey key{aspect->MarkerImage().get(),
                            static_cast<int>(aspect->MarkerType()),
                            aspect->MarkerScale(),
                            color.GetRGB().Red(),
                            color.GetRGB().Green(),
                            color.GetRGB().Blue(),
                            color.Alpha()};
        lastMarker = aspect.get();
        lastMarkers = &markers[key];
      }
      Markers& group = *lastMarkers;
      if (group.aspect.IsNull()) {
        group.aspect = new Graphic3d_AspectMarker3d(*aspect);
      }
      group.vertices += member->drawnPoints().size();
      group.from.push_back(member.get());
    }
  }
  std::vector<Group> made;
  made.reserve(lines.size() + markers.size());
  constexpr std::size_t most = static_cast<std::size_t>(std::numeric_limits<int>::max());
  for (const auto& [key, group] : lines) {
    (void)key;
    if (group.vertices == 0 || group.vertices > most) {
      continue;
    }
    occ::handle<Graphic3d_ArrayOfSegments> array = new Graphic3d_ArrayOfSegments(static_cast<int>(group.vertices));
    for (const SketchEntityShape* member : group.from) {
      for (const gp_Pnt& point : member->drawnSegments()) {
        array->AddVertex(point);
      }
    }
    // The base handles built explicitly: GCC 13 does not convert a derived
    // handle in a brace initialisation.
    made.push_back(
        Group{occ::handle<Graphic3d_Aspects>(group.aspect), occ::handle<Graphic3d_ArrayOfPrimitives>(array)});
  }
  for (const auto& [key, group] : markers) {
    (void)key;
    if (group.vertices == 0 || group.vertices > most) {
      continue;
    }
    occ::handle<Graphic3d_ArrayOfPoints> array = new Graphic3d_ArrayOfPoints(static_cast<int>(group.vertices));
    for (const SketchEntityShape* member : group.from) {
      for (const gp_Pnt& point : member->drawnPoints()) {
        array->AddVertex(point);
      }
    }
    // The base handles built explicitly: GCC 13 does not convert a derived
    // handle in a brace initialisation.
    made.push_back(
        Group{occ::handle<Graphic3d_Aspects>(group.aspect), occ::handle<Graphic3d_ArrayOfPrimitives>(array)});
  }
  return made;
}

void SketchEntityBatch::ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) {
  // Not pickable: its members are.
}

// ---------------------------------------------------------------------------
// SketchEntityBatches

SketchEntityBatches::SketchEntityBatches(const occ::handle<AIS_InteractiveContext>& context) : m_context(context) {}

SketchEntityBatches::~SketchEntityBatches() {
  letGo();
}

void SketchEntityBatches::letGo() {
  for (auto& [key, bin] : m_bins) {
    (void)key;
    for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
      for (const occ::handle<SketchEntityShape>& member : chunk->members) {
        // Not one taken away since and drawn by other batches.
        if (member->m_batches == this) {
          member->m_batches = nullptr;
          member->m_batch = nullptr;
        }
      }
    }
  }
  m_members = 0;
}

SketchEntityShape* SketchEntityBatches::drawnHere(AIS_InteractiveObject* member) const {
  auto* entity = dynamic_cast<SketchEntityShape*>(member);
  return entity != nullptr && entity->m_batches == this ? entity : nullptr;
}

void SketchEntityBatches::add(const occ::handle<SketchEntityShape>& member, Graphic3d_ZLayerId layer,
                              Graphic3d_DisplayPriority priority) {
  if (member.IsNull()) {
    return;
  }
  const std::pair<int, int> binKey(static_cast<int>(layer), static_cast<int>(priority));
  if (member->m_batches == this && member->m_bin == binKey) {
    changed(member.get());
    return;
  }
  if (member->m_batches != nullptr) {
    member->m_batches->remove(member.get());
  }
  Bin& bin = m_bins[binKey];
  bin.layer = layer;
  bin.priority = priority;
  if (bin.chunks.empty() || bin.chunks.back()->members.size() >= kChunkSize) {
    bin.chunks.push_back(new SketchEntityBatch());
  }
  SketchEntityBatch* batch = bin.chunks.back().get();
  batch->members.push_back(member);
  batch->dirty = true;
  m_dirty = true;
  member->m_batches = this;
  member->m_batch = batch;
  member->m_bin = binKey;
  ++m_members;
  // What a new member draws is taken at the next update with the others
  // (prepare(), stale until then); one moved here keeps what it took.
}

void SketchEntityBatches::remove(AIS_InteractiveObject* member) {
  SketchEntityShape* entity = drawnHere(member);
  if (entity == nullptr) {
    return;
  }
  // Taken out of its batch's list, which holds it until then, when the
  // batch is computed again.
  entity->m_batch->dirty = true;
  entity->m_batch->thinned = true;
  m_dirty = true;
  entity->m_batches = nullptr;
  entity->m_batch = nullptr;
  --m_members;
}

void SketchEntityBatches::changed(AIS_InteractiveObject* member) {
  if (SketchEntityShape* entity = drawnHere(member); entity != nullptr) {
    entity->m_batch->dirty = true;
    m_dirty = true;
  }
}

bool SketchEntityBatches::update() {
  if (!m_dirty || m_context.IsNull()) {
    return false;
  }
  m_dirty = false;
  bool computed = false;
  // This update's number: a member found in its batch's list is marked
  // with it, so that a second entry of it is dropped.
  const std::size_t listing = ++m_updates;
  // First the changed batches' lists: the members taken away or moved to
  // another batch leave a list, one listed twice (taken away and added
  // again) is kept once, and an empty batch goes; the members whose
  // drawing changed are gathered. A list that only grew holds none of the
  // first two and is not gone through for them (mitcad#6489).
  std::vector<SketchEntityShape*> stale;
  for (auto bin = m_bins.begin(); bin != m_bins.end();) {
    std::vector<occ::handle<SketchEntityBatch>>& chunks = bin->second.chunks;
    for (auto chunk = chunks.begin(); chunk != chunks.end();) {
      SketchEntityBatch* batch = chunk->get();
      if (!batch->dirty) {
        ++chunk;
        continue;
      }
      computed = true;
      std::vector<occ::handle<SketchEntityShape>>& members = batch->members;
      if (batch->thinned) {
        batch->thinned = false;
        members.erase(std::remove_if(members.begin(), members.end(),
                                     [this, batch, listing](const occ::handle<SketchEntityShape>& member) {
                                       if (member->m_batches != this || member->m_batch != batch ||
                                           member->m_listed == listing) {
                                         return true;
                                       }
                                       member->m_listed = listing;
                                       return false;
                                     }),
                      members.end());
      }
      if (members.empty()) {
        if (batch->HasInteractiveContext()) {
          m_context->Remove(*chunk, false);
        }
        chunk = chunks.erase(chunk);
        continue;
      }
      for (const occ::handle<SketchEntityShape>& member : members) {
        if (member->stale()) {
          stale.push_back(member.get());
        }
      }
      ++chunk;
    }
    if (chunks.empty()) {
      bin = m_bins.erase(bin);
    } else {
      ++bin;
    }
  }
  // What they draw, taken on all cores (a dense drawing's tens of
  // thousands at its open): each task reads its own member, its shape and
  // its drawer, and writes that member only (each is listed once).
  OSD_Parallel::For(
      0, static_cast<int>(stale.size()), [&stale](int i) { stale[static_cast<std::size_t>(i)]->prepare(); },
      stale.size() < 64);
  m_lastPrepared = stale.size();
  m_lastComputed = 0;
  // Their groups made on all cores (mitcad#5392: a dense drawing's 40
  // batches copied their members' 78 000 lines and points into their
  // arrays one batch after the other): each task reads its own batch's
  // members, which the prepare() above has finished, and writes that
  // batch only.
  std::vector<SketchEntityBatch*> changed;
  for (auto& [key, bin] : m_bins) {
    (void)key;
    for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
      if (chunk->dirty) {
        changed.push_back(chunk.get());
      }
    }
  }
  OSD_Parallel::For(
      0, static_cast<int>(changed.size()), [&changed](int i) { changed[static_cast<std::size_t>(i)]->build(); },
      changed.size() < 2);
  // Then the changed batches computed, or displayed when new, each from
  // its groups made above.
  for (auto& [key, bin] : m_bins) {
    (void)key;
    for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
      if (!chunk->dirty) {
        continue;
      }
      chunk->dirty = false;
      ++m_lastComputed;
      if (m_context->IsDisplayed(chunk)) {
        m_context->RecomputePrsOnly(chunk, false);
      } else {
        chunk->SetZLayer(bin.layer);
        m_context->Display(chunk, 0, -1, false);
        m_context->SetZLayer(chunk, bin.layer);
        m_context->SetDisplayPriority(chunk, bin.priority);
      }
      // Groups its presentation did not take are not kept for a later one.
      chunk->forgetBuilt();
    }
  }
  return computed;
}

void SketchEntityBatches::setShown(bool shown) {
  if (m_context.IsNull()) {
    return;
  }
  for (const auto& [key, bin] : m_bins) {
    (void)key;
    for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
      if (!chunk->HasInteractiveContext()) {
        continue; // not computed yet: update() displays it
      }
      if (shown) {
        m_context->Display(chunk, 0, -1, false);
      } else {
        m_context->Erase(chunk, false);
      }
    }
  }
}

void SketchEntityBatches::removeAll() {
  if (!m_context.IsNull()) {
    for (const auto& [key, bin] : m_bins) {
      (void)key;
      for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
        if (chunk->HasInteractiveContext()) {
          m_context->Remove(chunk, false);
        }
      }
    }
  }
  letGo();
  m_bins.clear();
  m_dirty = false;
}

void SketchEntityBatches::release() {
  letGo();
  m_bins.clear();
  m_dirty = false;
  m_context.Nullify();
}

void SketchEntityBatches::memberBoxes(std::vector<Bnd_Box>& boxes,
                                      std::unordered_set<const Graphic3d_Structure*>& structures) const {
  for (const auto& [key, bin] : m_bins) {
    (void)key;
    for (const occ::handle<SketchEntityBatch>& chunk : bin.chunks) {
      if (chunk.IsNull()) {
        continue;
      }
      for (const occ::handle<PrsMgr_Presentation>& presentation : chunk->Presentations()) {
        structures.insert(presentation.get());
      }
      for (const occ::handle<SketchEntityShape>& member : chunk->members) {
        if (!member.IsNull() && member->m_batch == chunk.get()) {
          boxes.push_back(static_cast<AIS_Shape&>(*member).BoundingBox());
        }
      }
    }
  }
}

std::vector<occ::handle<AIS_InteractiveObject>> SketchEntityBatches::drawnObjects() const {
  std::vector<occ::handle<AIS_InteractiveObject>> drawn;
  drawn.reserve(objects());
  for (const auto& [key, bin] : m_bins) {
    (void)key;
    drawn.insert(drawn.end(), bin.chunks.begin(), bin.chunks.end());
  }
  return drawn;
}

std::size_t SketchEntityBatches::objects() const {
  std::size_t count = 0;
  for (const auto& [key, bin] : m_bins) {
    (void)key;
    count += bin.chunks.size();
  }
  return count;
}

} // namespace mitcad
