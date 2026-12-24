// SPDX-License-Identifier: MIT
#include "view/SketchEntityBatch.hpp"

#include <algorithm>
#include <limits>
#include <tuple>

#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_Group.hxx>
#include <NCollection_IndexedMap.hxx>
#include <OSD_Parallel.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <Standard_Failure.hxx>
#include <StdPrs_WFShape.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>

#include "view/HiddenEdgeLines.hpp"

namespace mitcad {

namespace {

// Appends a polyline's segments, none without length (a wide line's quad
// needs a direction).
void appendSegments(const std::vector<gp_Pnt>& line, std::vector<gp_Pnt>& segments) {
  for (std::size_t i = 1; i < line.size(); ++i) {
    if (line[i - 1].SquareDistance(line[i]) > 0.0) {
      segments.push_back(line[i - 1]);
      segments.push_back(line[i]);
    }
  }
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
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    appendSegments(edgePolyline(TopoDS::Edge(edges(i))), segments);
  }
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
  for (const occ::handle<SketchEntityShape>& member : members) {
    if (member.IsNull() || member->DisplayStatus() == PrsMgr_DisplayStatus_Erased) {
      continue;
    }
    const occ::handle<Prs3d_Drawer>& drawer = member->Attributes();
    if (!member->drawnSegments().empty() && !drawer->WireAspect().IsNull() &&
        !drawer->WireAspect()->Aspect().IsNull()) {
      const occ::handle<Graphic3d_AspectLine3d>& aspect = drawer->WireAspect()->Aspect();
      const Quantity_ColorRGBA& color = aspect->ColorRGBA();
      const LineKey key{color.GetRGB().Red(),
                        color.GetRGB().Green(),
                        color.GetRGB().Blue(),
                        color.Alpha(),
                        aspect->LineWidth(),
                        static_cast<int>(aspect->LineType()),
                        static_cast<int>(aspect->AlphaMode()),
                        aspect->AlphaCutoff()};
      Lines& group = lines[key];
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
      const Quantity_ColorRGBA& color = aspect->ColorRGBA();
      const MarkerKey key{aspect->MarkerImage().get(),
                          static_cast<int>(aspect->MarkerType()),
                          aspect->MarkerScale(),
                          color.GetRGB().Red(),
                          color.GetRGB().Green(),
                          color.GetRGB().Blue(),
                          color.Alpha()};
      Markers& group = markers[key];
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
  // The members may outlive the batches (the view's lists): they tell
  // nothing any more.
  for (auto& [object, place] : m_where) {
    (void)object;
    place.member->setBatches(nullptr);
  }
}

void SketchEntityBatches::add(const occ::handle<SketchEntityShape>& member, Graphic3d_ZLayerId layer,
                              Graphic3d_DisplayPriority priority) {
  if (member.IsNull()) {
    return;
  }
  const std::pair<int, int> binKey(static_cast<int>(layer), static_cast<int>(priority));
  // Looked up and, when new, placed at once (mitcad#5495: twice before,
  // for each of a dense drawing's 77 813 members).
  auto place = m_where.try_emplace(member.get());
  if (!place.second) {
    if (place.first->second.bin == binKey) {
      changed(member.get());
      return;
    }
    remove(member.get());
    place = m_where.try_emplace(member.get());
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
  place.first->second.batch = batch;
  place.first->second.bin = binKey;
  place.first->second.member = member.get();
  member->setBatches(this);
  // What a new member draws is taken at the next update with the others
  // (prepare(), stale until then); one moved here keeps what it took.
}

void SketchEntityBatches::remove(const AIS_InteractiveObject* member) {
  const auto found = m_where.find(member);
  if (found == m_where.end()) {
    return;
  }
  // Taken out of its batch's list when the batch is computed again.
  found->second.batch->dirty = true;
  m_dirty = true;
  found->second.member->setBatches(nullptr);
  m_where.erase(found);
}

void SketchEntityBatches::changed(const AIS_InteractiveObject* member) {
  const auto found = m_where.find(member);
  if (found == m_where.end()) {
    return;
  }
  found->second.batch->dirty = true;
  m_dirty = true;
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
  // drawing changed are gathered.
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
      members.erase(std::remove_if(members.begin(), members.end(),
                                   [this, batch, listing](const occ::handle<SketchEntityShape>& member) {
                                     const auto found = m_where.find(member.get());
                                     if (found == m_where.end() || found->second.batch != batch ||
                                         found->second.listed == listing) {
                                       return true;
                                     }
                                     found->second.listed = listing;
                                     return false;
                                   }),
                    members.end());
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

void SketchEntityBatches::release() {
  for (auto& [object, place] : m_where) {
    (void)object;
    place.member->setBatches(nullptr);
  }
  m_where.clear();
  m_bins.clear();
  m_dirty = false;
  m_context.Nullify();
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
