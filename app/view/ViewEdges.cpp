// SPDX-License-Identifier: MIT
#include "view/ViewEdges.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <deque>
#include <exception>
#include <iterator>
#include <map>
#include <mutex>
#include <set>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <Standard_Failure.hxx>
#include <StdPrs_WFShape.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_BRepSelectionTool.hxx>
#include <StdSelect_Shape.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/smooth_seams.hpp"
#include "view/ViewTessellation.hpp"

namespace mitcad {

occ::handle<Poly_Polygon3D> viewEdgePolygon(const TopoDS_Edge& edge) {
  if (edge.IsNull() || BRep_Tool::Degenerated(edge) || !BRep_Tool::IsGeometric(edge)) {
    return {};
  }
  try {
    const BRepAdaptor_Curve curve(edge);
    double deviation = kViewEdgeDeviation;
    constexpr int kRounds = 12;
    for (int round = 0; round < kRounds; ++round, deviation *= 4.0) {
      const GCPnts_TangentialDeflection points(curve, kViewEdgeAngle, deviation, 2, 1.0e-9, 1.0e-7);
      const int count = points.NbPoints();
      if (count < 2) {
        return {};
      }
      if (count > kViewEdgeMaxPoints && round + 1 < kRounds) {
        continue; // a curve of metres: coarser
      }
      NCollection_Array1<gp_Pnt> nodes(1, count);
      NCollection_Array1<double> parameters(1, count);
      for (int i = 1; i <= count; ++i) {
        nodes(i) = points.Value(i);
        parameters(i) = points.Parameter(i);
      }
      occ::handle<Poly_Polygon3D> polygon = new Poly_Polygon3D(nodes, parameters);
      polygon->Deflection(deviation);
      return polygon;
    }
  } catch (const Standard_Failure&) {
    // Drawn from its curve by the presentation, as before.
  }
  return {};
}

void giveViewEdgePolygons(const TopoDS_Shape& own) {
  if (own.IsNull()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(own, TopAbs_EDGE, edges);
  BRep_Builder builder;
  for (int i = 1; i <= edges.Extent(); ++i) {
    // In the edge's own frame: its other places take it moved with them.
    const TopoDS_Edge bare = TopoDS::Edge(edges(i).Located(TopLoc_Location()));
    const occ::handle<Poly_Polygon3D> polygon = viewEdgePolygon(bare);
    if (!polygon.IsNull()) {
      builder.UpdateEdge(bare, polygon);
    }
  }
}

void giveViewEdgePolygons(const std::vector<TopoDS_Shape>& own) {
  // Each edge once, unlocated (the map's key is the edge and its place):
  // two tasks never write the same edge.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  edges.ReSize(own.size());
  for (const TopoDS_Shape& shape : own) {
    if (shape.IsNull() || shape.ShapeType() == TopAbs_VERTEX) {
      continue;
    }
    // A dense drawing's curves are an edge each (mitcad#6489: a map of its
    // own was made for each of its 50 192 curves and points).
    if (shape.ShapeType() == TopAbs_EDGE) {
      edges.Add(shape.Located(TopLoc_Location()).Oriented(TopAbs_FORWARD));
      continue;
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> ofShape;
    TopExp::MapShapes(shape, TopAbs_EDGE, ofShape);
    for (int i = 1; i <= ofShape.Extent(); ++i) {
      edges.Add(ofShape(i).Located(TopLoc_Location()).Oriented(TopAbs_FORWARD));
    }
  }
  OSD_Parallel::For(
      1, edges.Extent() + 1,
      [&edges](int i) {
        try {
          const TopoDS_Edge bare = TopoDS::Edge(edges(i));
          const occ::handle<Poly_Polygon3D> polygon = viewEdgePolygon(bare);
          if (!polygon.IsNull()) {
            BRep_Builder().UpdateEdge(bare, polygon);
          }
        } catch (const Standard_Failure&) {
          // Drawn from its curve, as an edge without a polygon is.
        }
      },
      edges.Extent() < 64);
}

namespace {

// A new edge on the edge's curve and range (unlocated, forward) with its
// polyline as its 3D polygon; null when the edge has no curve or the new
// edge cannot be made (it is then drawn as it is). Only reads the edge.
TopoDS_Edge detachedCopy(const TopoDS_Edge& edge) {
  const TopoDS_Edge bare = TopoDS::Edge(edge.Located(TopLoc_Location()).Oriented(TopAbs_FORWARD));
  if (BRep_Tool::Degenerated(bare)) {
    return {};
  }
  try {
    double first = 0.0;
    double last = 0.0;
    // The curve in the edge's frame (transformed into a new one when the
    // edge keeps it with a location of its own).
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(bare, first, last);
    if (curve.IsNull()) {
      return {};
    }
    BRepBuilderAPI_MakeEdge maker(curve, first, last);
    if (!maker.IsDone()) {
      return {};
    }
    TopoDS_Edge copy = maker.Edge();
    const occ::handle<Poly_Polygon3D> polygon = viewEdgePolygon(copy);
    if (polygon.IsNull()) {
      return {};
    }
    BRep_Builder().UpdateEdge(copy, polygon);
    return copy;
  } catch (const Standard_Failure&) {
    return {};
  }
}

// The compound drawn for `shape`: each edge's copy where and as the shape
// has the edge (`copyOf` null: the edge itself), but the edges `leftOut`
// takes, and the free vertices; `count` the edges in it.
template <class CopyOf, class LeftOut>
TopoDS_Shape drawnCompound(const TopoDS_Shape& shape, const CopyOf& copyOf, const LeftOut& leftOut,
                           std::size_t& count) {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  count = 0;
  if (shape.IsNull()) {
    return compound;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Shape& edge = edges(i);
    if (leftOut(edge)) {
      continue;
    }
    ++count;
    const TopoDS_Edge copy = copyOf(edge);
    builder.Add(compound, copy.IsNull() ? edge : copy.Located(edge.Location()).Oriented(edge.Orientation()));
  }
  for (TopExp_Explorer vertex(shape, TopAbs_VERTEX, TopAbs_EDGE); vertex.More(); vertex.Next()) {
    builder.Add(compound, vertex.Current());
  }
  return compound;
}

} // namespace

// An edge's 3D curve as its data keeps it (mitcad#5609): the curve object,
// its frame in the edge's and its range; no curve for a degenerated edge or
// one without a 3D curve. Two edges with the same give the same copy
// (detachedCopy reads nothing else).
struct ViewEdges::EdgeCurve {
  const TopoDS_TShape* edge = nullptr; // the source's edge
  const Geom_Curve* curve = nullptr;
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  // Its copy offered to the bodies made after (made here or taken by its
  // curve), not one of the `caches`' (a placement's partner), whose own
  // body offers it already: a design of many placed copies of one body
  // stores each of its curves once.
  bool offered = false;

  bool sameCurve(const EdgeCurve& other) const {
    return curve != nullptr && curve == other.curve && first == other.first && last == other.last &&
           location.IsEqual(other.location);
  }
};

namespace {

// The bodies' copies by their curves (ViewEdges::forBody, mitcad#5609),
// shared by the window's thread and the model's jobs. It keeps no body's
// copies alive: a use whose body is gone is let go when met, and all such
// uses at the next sweep, once the uses stored have grown to twice what the
// last sweep left. A live body keeps its edges and so their curves: a
// curve's address found with a live body is that body's curve.
struct BodyCurveUse {
  ViewEdges::EdgeCurve curve;
  std::weak_ptr<const ViewEdges> body;
};

struct BodyEdgeIndex {
  std::mutex mutex;
  std::unordered_map<const Geom_Curve*, std::vector<BodyCurveUse>> byCurve;
  // The bodies by their source's TShape, for madeForBody and takeForBody.
  std::unordered_map<const TopoDS_TShape*, std::vector<std::weak_ptr<const ViewEdges>>> bySource;
  // Made in a model's job and kept for the view (prepareForBody).
  std::deque<std::shared_ptr<const ViewEdges>> prepared;
  std::size_t uses = 0;
  std::size_t sweptAt = 0;

  void sweep() {
    uses = 0;
    for (auto it = byCurve.begin(); it != byCurve.end();) {
      std::vector<BodyCurveUse>& list = it->second;
      list.erase(std::remove_if(list.begin(), list.end(), [](const BodyCurveUse& use) { return use.body.expired(); }),
                 list.end());
      uses += list.size();
      it = list.empty() ? byCurve.erase(it) : std::next(it);
    }
    for (auto it = bySource.begin(); it != bySource.end();) {
      std::vector<std::weak_ptr<const ViewEdges>>& list = it->second;
      list.erase(std::remove_if(list.begin(), list.end(),
                                [](const std::weak_ptr<const ViewEdges>& body) { return body.expired(); }),
                 list.end());
      uses += list.size();
      it = list.empty() ? bySource.erase(it) : std::next(it);
    }
    sweptAt = uses;
  }

  // A live body made for `shape` itself; under the lock.
  std::shared_ptr<const ViewEdges> madeFor(const TopoDS_Shape& shape) {
    const auto found = bySource.find(shape.TShape().get());
    if (found == bySource.end()) {
      return {};
    }
    for (const std::weak_ptr<const ViewEdges>& made : found->second) {
      std::shared_ptr<const ViewEdges> alive = made.lock();
      if (alive && alive->source().IsSame(shape)) {
        return alive;
      }
    }
    return {};
  }
};

// Never destroyed: the view and the jobs may use it until the process ends.
BodyEdgeIndex& bodyEdgeIndex() {
  static BodyEdgeIndex* const bodies = new BodyEdgeIndex();
  return *bodies;
}

ViewEdges::EdgeCurve curveOfEdge(const TopoDS_Edge& edge) {
  ViewEdges::EdgeCurve found;
  found.edge = edge.TShape().get();
  const TopoDS_Edge bare = TopoDS::Edge(edge.Located(TopLoc_Location()));
  try {
    if (BRep_Tool::Degenerated(bare)) {
      return found;
    }
    const occ::handle<Geom_Curve>& curve = BRep_Tool::Curve(bare, found.location, found.first, found.last);
    found.curve = curve.get();
  } catch (const Standard_Failure&) {
    found.curve = nullptr;
  }
  return found;
}

} // namespace

ViewEdges::ViewEdges(const TopoDS_Shape& shape, const std::vector<const ViewEdges*>& caches,
                     const geometry::Shape* named, const std::vector<ViewEdgePieces>& pieces) {
  build(shape, caches, named, nullptr);
  if (pieces.empty() || shape.IsNull()) {
    return;
  }
  // Drawn anew without the edges that have pieces, then those (mitcad#7648).
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> replaced;
  for (const ViewEdgePieces& edge : pieces) {
    replaced.Add(edge.edge);
  }
  m_drawn = drawnCompound(
      shape, [this](const TopoDS_Shape& edge) { return copyOf(edge); },
      [this, &replaced](const TopoDS_Shape& edge) { return smoothSeam(edge) || replaced.Contains(edge); },
      m_drawnCount);
  BRep_Builder builder;
  for (const ViewEdgePieces& edge : pieces) {
    if (smoothSeam(edge.edge)) {
      continue; // left out of what is drawn, cut or not
    }
    for (const TopoDS_Shape& piece : edge.drawn) {
      builder.Add(m_drawn, piece);
      ++m_drawnCount;
    }
  }
}

std::shared_ptr<const ViewEdges> ViewEdges::forBody(const TopoDS_Shape& shape,
                                                    const std::vector<const ViewEdges*>& caches,
                                                    const geometry::Shape* named) {
  std::shared_ptr<ViewEdges> made(new ViewEdges());
  std::vector<EdgeCurve> curves;
  made->build(shape, caches, named, &curves);
  std::shared_ptr<const ViewEdges> body = made;
  if (shape.IsNull()) {
    return body;
  }
  BodyEdgeIndex& bodies = bodyEdgeIndex();
  const std::lock_guard<std::mutex> lock(bodies.mutex);
  for (const EdgeCurve& curve : curves) {
    if (curve.offered && curve.curve != nullptr && made->m_copies.count(curve.edge) > 0) {
      bodies.byCurve[curve.curve].push_back(BodyCurveUse{curve, body});
      ++bodies.uses;
    }
  }
  // Found by its shape, but not a placement drawn from its partner's copies
  // (an occurrence, a pattern's copy): their many places of one shape's
  // data would each be looked through (mitcad#4664); the jobs ask for the
  // bodies' own shapes.
  const bool placement = std::any_of(caches.begin(), caches.end(), [&shape](const ViewEdges* cache) {
    return cache != nullptr && cache->source().IsPartner(shape) && !cache->source().IsSame(shape);
  });
  if (!placement) {
    bodies.bySource[shape.TShape().get()].push_back(body);
    ++bodies.uses;
  }
  if (bodies.uses > 2 * bodies.sweptAt + 8192) {
    bodies.sweep();
  }
  return body;
}

std::shared_ptr<const ViewEdges> ViewEdges::prepareForBody(const TopoDS_Shape& shape, const geometry::Shape* named) {
  if (shape.IsNull() || madeForBody(shape)) {
    return {};
  }
  std::shared_ptr<const ViewEdges> body = forBody(shape, {}, named);
  BodyEdgeIndex& bodies = bodyEdgeIndex();
  const std::lock_guard<std::mutex> lock(bodies.mutex);
  bodies.prepared.push_back(body);
  while (bodies.prepared.size() > kPreparedBodies) {
    bodies.prepared.pop_front();
  }
  return body;
}

std::shared_ptr<const ViewEdges> ViewEdges::takeForBody(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return {};
  }
  BodyEdgeIndex& bodies = bodyEdgeIndex();
  std::shared_ptr<const ViewEdges> released; // let go after the lock
  const std::lock_guard<std::mutex> lock(bodies.mutex);
  std::shared_ptr<const ViewEdges> found = bodies.madeFor(shape);
  if (found) {
    const auto kept = std::find(bodies.prepared.begin(), bodies.prepared.end(), found);
    if (kept != bodies.prepared.end()) {
      released = std::move(*kept);
      bodies.prepared.erase(kept);
    }
  }
  return found;
}

bool ViewEdges::madeForBody(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return false;
  }
  BodyEdgeIndex& bodies = bodyEdgeIndex();
  const std::lock_guard<std::mutex> lock(bodies.mutex);
  return bodies.madeFor(shape) != nullptr;
}

void ViewEdges::build(const TopoDS_Shape& shape, const std::vector<const ViewEdges*>& caches,
                      const geometry::Shape* named, std::vector<EdgeCurve>* curves) {
  m_source = shape;
  if (shape.IsNull()) {
    return;
  }
  // Each step's time (mitcad#5649).
  auto clock = std::chrono::steady_clock::now();
  const auto lap = [&clock]() {
    const auto now = std::chrono::steady_clock::now();
    const double ms = std::chrono::duration<double, std::milli>(now - clock).count();
    clock = now;
    return ms;
  };
  // The smooth seams (mitcad#1773): a cache of the same shape's (the body
  // a highlight of the whole of it is drawn over) knows them already.
  const ViewEdges* same = nullptr;
  if (named == nullptr) {
    for (const ViewEdges* cache : caches) {
      if (cache != nullptr && cache->source().IsPartner(shape)) {
        same = cache;
        break;
      }
    }
  }
  if (same != nullptr) {
    m_seams = same->m_seams;
  } else {
    const geometry::ShapeMap seams = geometry::smooth_seams(shape, named);
    for (int i = 1; i <= seams.Extent(); ++i) {
      m_seams.insert(seams(i).TShape().get());
    }
  }
  m_steps.seams = lap();
  // Each edge once (its TShape), wherever the shape has it: mapped once
  // (the map's key is the edge and its place; an edge in two places of
  // the shape is skipped by its TShape below).
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<TopoDS_Edge> fresh;
  std::vector<std::size_t> freshCurves; // forBody's: each fresh edge's in `curves`
  std::unordered_set<const TopoDS_TShape*> seen;
  seen.reserve(static_cast<std::size_t>(edges.Extent()));
  m_copies.reserve(static_cast<std::size_t>(edges.Extent()));
  if (curves != nullptr) {
    curves->reserve(static_cast<std::size_t>(edges.Extent()));
  }
  for (int e = 1; e <= edges.Extent(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(e));
    const TopoDS_TShape* key = edge.TShape().get();
    if (!seen.insert(key).second) {
      continue;
    }
    if (curves != nullptr) {
      curves->push_back(curveOfEdge(edge));
    }
    TopoDS_Edge known;
    for (const ViewEdges* cache : caches) {
      if (cache != nullptr) {
        known = cache->copyOf(edge);
        if (!known.IsNull()) {
          break;
        }
      }
    }
    if (!known.IsNull()) {
      m_copies.emplace(key, known);
    } else {
      fresh.push_back(edge);
      if (curves != nullptr) {
        curves->back().offered = true;
        freshCurves.push_back(curves->size() - 1);
      }
    }
  }
  // forBody's (mitcad#5609): the copies of edges on the same curve, frame
  // and range that the bodies made before have, whose data is another.
  if (curves != nullptr && !fresh.empty()) {
    std::vector<TopoDS_Edge> left;
    BodyEdgeIndex& bodies = bodyEdgeIndex();
    const std::lock_guard<std::mutex> lock(bodies.mutex);
    for (std::size_t i = 0; i < fresh.size(); ++i) {
      const EdgeCurve& curve = (*curves)[freshCurves[i]];
      TopoDS_Edge known;
      const auto uses = curve.curve != nullptr ? bodies.byCurve.find(curve.curve) : bodies.byCurve.end();
      if (uses != bodies.byCurve.end()) {
        for (const BodyCurveUse& use : uses->second) {
          if (!use.curve.sameCurve(curve)) {
            continue;
          }
          if (const std::shared_ptr<const ViewEdges> body = use.body.lock()) {
            const auto copy = body->m_copies.find(use.curve.edge);
            if (copy != body->m_copies.end()) {
              known = copy->second;
              break;
            }
          }
        }
      }
      if (!known.IsNull()) {
        m_copies.emplace(curve.edge, known);
        ++m_fromBodies;
      } else {
        left.push_back(fresh[i]);
      }
    }
    fresh = std::move(left);
  }
  m_steps.walk = lap();
  // The new copies on all cores: each task reads its own edge and makes
  // new edges only.
  std::vector<TopoDS_Edge> made(fresh.size());
  OSD_Parallel::For(
      0, static_cast<int>(fresh.size()),
      [&fresh, &made](int i) { made[static_cast<std::size_t>(i)] = detachedCopy(fresh[static_cast<std::size_t>(i)]); },
      fresh.size() < 64);
  for (std::size_t i = 0; i < fresh.size(); ++i) {
    if (!made[i].IsNull()) {
      m_copies.emplace(fresh[i].TShape().get(), made[i]);
      ++m_made;
    }
  }
  m_steps.made = lap();
  m_drawn = drawnCompound(
      shape, [this](const TopoDS_Shape& edge) { return copyOf(edge); },
      [this](const TopoDS_Shape& edge) { return smoothSeam(edge); }, m_drawnCount);
  m_steps.drawn = lap();
}

bool ViewEdges::smoothSeam(const TopoDS_Shape& edge) const {
  return !edge.IsNull() && !m_seams.empty() && m_seams.count(edge.TShape().get()) > 0;
}

TopoDS_Edge ViewEdges::copyOf(const TopoDS_Shape& edge) const {
  if (edge.IsNull()) {
    return {};
  }
  const auto found = m_copies.find(edge.TShape().get());
  return found != m_copies.end() ? found->second : TopoDS_Edge();
}

std::pair<std::size_t, std::size_t> ViewEdges::sharedWith(const ViewEdges& body) const {
  std::size_t both = 0;
  std::size_t shared = 0;
  for (const auto& [key, copy] : m_copies) {
    const auto found = body.m_copies.find(key);
    if (found == body.m_copies.end()) {
      continue;
    }
    ++both;
    if (found->second.TShape() == copy.TShape()) {
      ++shared;
    }
  }
  return {both, shared};
}

void drawViewEdges(const occ::handle<Prs3d_Presentation>& presentation, const TopoDS_Shape& drawn,
                   const occ::handle<Prs3d_Drawer>& drawer, const occ::handle<Prs3d_LineAspect>& aspect) {
  if (drawn.IsNull()) {
    return;
  }
  // Never meshed: the copies carry their polylines (an edge drawn as it is
  // has the meshes a job made).
  occ::handle<Prs3d_Drawer> lines = new Prs3d_Drawer();
  lines->SetLink(drawer);
  lines->SetAutoTriangulation(false);
  if (!aspect.IsNull()) {
    lines->SetWireAspect(aspect);
    lines->SetFreeBoundaryAspect(aspect);
    lines->SetUnFreeBoundaryAspect(aspect);
  }
  try {
    StdPrs_WFShape::Add(presentation, drawn, lines);
  } catch (const Standard_Failure&) {
    // Nothing drawn rather than a view that fails.
  }
}

namespace {

// The highlight of a face or an edge of an object the view draws. A face
// without a triangulation that is not meshed here (limitPartMeshing) is
// drawn by its boundary alone: OCCT would work out lines across its surface
// for it, on the UI thread.
class DrawnPart : public FineLines<StdSelect_Shape> {
public:
  using FineLines<StdSelect_Shape>::FineLines;

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override {
    const occ::handle<Prs3d_Drawer>& drawer = Attributes();
    if (mode == AIS_Shaded && m_edges && !drawer.IsNull() && !drawer->IsAutoTriangulation() &&
        m_edges->source().ShapeType() == TopAbs_FACE) {
      TopLoc_Location location;
      if (BRep_Tool::Triangulation(TopoDS::Face(m_edges->source()), location).IsNull()) {
        drawViewEdges(presentation, m_edges->drawn(), drawer, drawer->FaceBoundaryAspect());
        return;
      }
    }
    FineLines<StdSelect_Shape>::Compute(manager, presentation, mode);
  }
};

// An owner of a decomposed face or edge whose highlight (the hover, OCCT's
// own selection highlight) is drawn with the lines of the copies: its
// presentation (StdSelect_BRepOwner's myPrsSh) made here before the base
// class would make one of the model's shape.
class DrawnPartOwner : public StdSelect_BRepOwner {
public:
  DrawnPartOwner(const occ::handle<StdSelect_BRepOwner>& owner, std::shared_ptr<const ViewEdges> edges)
      : StdSelect_BRepOwner(owner->Shape(), owner->Priority(), owner->ComesFromDecomposition()),
        m_edges(std::move(edges)) {
    SetSelectable(owner->Selectable());
  }

  void HilightWithColor(const occ::handle<PrsMgr_PresentationManager>& manager,
                        const occ::handle<Prs3d_Drawer>& style, const int mode) override {
    if (!myPrsSh.IsNull() && myPrsSh->ToBeUpdated(true)) {
      myPrsSh.Nullify();
    }
    if (myPrsSh.IsNull() && m_edges) {
      const std::vector<const ViewEdges*> caches{m_edges.get()};
      myPrsSh = new DrawnPart(std::make_shared<const ViewEdges>(Shape(), caches), Shape(), style);
      // Not meshed here when its body is not (mitcad#6083).
      limitPartMeshing(Shape(), myPrsSh->Attributes(), Selectable());
    }
    StdSelect_BRepOwner::HilightWithColor(manager, style, mode);
  }

private:
  std::shared_ptr<const ViewEdges> m_edges;
};

} // namespace

void dropSmoothSeams(const occ::handle<SelectMgr_Selection>& selection, const ViewEdges& edges) {
  if (selection.IsNull() || edges.seamCount() == 0) {
    return;
  }
  // The entities kept, in their order; the rest are let go as they are
  // (SelectMgr_Selection::Clear would also clear the kept ones' owners).
  NCollection_DynamicArray<occ::handle<SelectMgr_SensitiveEntity>>& entities = selection->ChangeEntities();
  std::vector<occ::handle<SelectMgr_SensitiveEntity>> kept;
  kept.reserve(static_cast<std::size_t>(entities.Length()));
  for (int i = 0; i < entities.Length(); ++i) {
    const occ::handle<SelectMgr_SensitiveEntity>& entity = entities.Value(i);
    if (!entity.IsNull() && !entity->BaseSensitive().IsNull()) {
      const occ::handle<StdSelect_BRepOwner> owner =
          occ::handle<StdSelect_BRepOwner>::DownCast(entity->BaseSensitive()->OwnerId());
      if (!owner.IsNull() && owner->ComesFromDecomposition() && owner->HasShape() &&
          owner->Shape().ShapeType() == TopAbs_EDGE && edges.smoothSeam(owner->Shape())) {
        continue;
      }
    }
    kept.push_back(entity);
  }
  if (kept.size() == static_cast<std::size_t>(entities.Length())) {
    return;
  }
  entities.Clear();
  for (const occ::handle<SelectMgr_SensitiveEntity>& entity : kept) {
    entities.Append(entity);
  }
}

void drawOwnersFrom(const occ::handle<SelectMgr_Selection>& selection, const std::shared_ptr<const ViewEdges>& edges) {
  if (selection.IsNull() || !edges) {
    return;
  }
  // One new owner for each owner of the selection (its entities may share one).
  std::map<const SelectMgr_EntityOwner*, occ::handle<SelectMgr_EntityOwner>> replaced;
  const auto& entities = selection->Entities();
  for (int i = 0; i < entities.Length(); ++i) {
    const occ::handle<SelectMgr_SensitiveEntity>& entity = entities.Value(i);
    if (entity.IsNull() || entity->BaseSensitive().IsNull()) {
      continue;
    }
    const occ::handle<Select3D_SensitiveEntity>& sensitive = entity->BaseSensitive();
    const occ::handle<StdSelect_BRepOwner> owner = occ::handle<StdSelect_BRepOwner>::DownCast(sensitive->OwnerId());
    if (owner.IsNull() || !owner->ComesFromDecomposition() || !owner->HasShape()) {
      continue;
    }
    const TopAbs_ShapeEnum type = owner->Shape().ShapeType();
    if (type != TopAbs_EDGE && type != TopAbs_FACE) {
      continue;
    }
    auto known = replaced.find(owner.get());
    if (known == replaced.end()) {
      known = replaced.emplace(owner.get(), new DrawnPartOwner(owner, edges)).first;
    }
    sensitive->Set(known->second);
  }
}

bool partPicksOnAllCores(const occ::handle<SelectMgr_Selection>& selection, const occ::handle<AIS_Shape>& object,
                         int mode, const std::shared_ptr<const ViewEdges>& edges) {
  // Fewer are made in no time to speak of.
  constexpr std::size_t kLargeBody = 5000;
  constexpr int kBlock = 256;
  // AIS_Shape's own (the defaults of StdSelect_BRepSelectionTool::Load).
  constexpr int kPointsOnEdge = 9;
  constexpr double kMaxParameter = 500.0;
  if (selection.IsNull() || object.IsNull() || !edges || edges->size() < kLargeBody || object->Shape().IsNull()) {
    return false;
  }
  const TopAbs_ShapeEnum type = AIS_Shape::SelectionType(mode);
  if (type != TopAbs_FACE && type != TopAbs_EDGE && type != TopAbs_VERTEX) {
    return false;
  }
  const TopoDS_Shape& shape = object->Shape();
  const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
  if (drawer.IsNull() || drawer->TypeOfDeflection() == Aspect_TOD_RELATIVE) {
    return false; // OCCT works its deflection out, and writes it to the drawer
  }
  const bool meshes = drawer->IsAutoTriangulation();
  if (meshes && !BRepTools::Triangulation(shape, Precision::Infinite(), true)) {
    return false; // OCCT meshes it first
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> parts;
  TopExp::MapShapes(shape, type, parts);
  const int count = parts.Extent();
  if (count < 2) {
    return false; // no part of it: the shape itself
  }
  const int priority = StdSelect_BRepSelectionTool::GetStandardPriority(shape, type);
  const double deflection = drawer->MaximalChordialDeviation();
  const double angle = drawer->DeviationAngle();
  // Each task reads its parts, which nothing writes meanwhile, and makes
  // their owners and picks in a selection of its own.
  const int blocks = (count + kBlock - 1) / kBlock;
  std::vector<std::vector<occ::handle<Select3D_SensitiveEntity>>> made(static_cast<std::size_t>(blocks));
  std::atomic<bool> failed{false};
  OSD_Parallel::For(0, blocks, [&](int block) {
    try {
      const occ::handle<SelectMgr_Selection> own = new SelectMgr_Selection(mode);
      const int last = std::min(count, (block + 1) * kBlock);
      for (int at = block * kBlock + 1; at <= last; ++at) {
        const TopoDS_Shape& part = parts.FindKey(at);
        if (type == TopAbs_EDGE && edges->smoothSeam(part)) {
          continue; // dropSmoothSeams
        }
        occ::handle<StdSelect_BRepOwner> owner = new StdSelect_BRepOwner(part, priority, true);
        owner->SetSelectable(object);
        if (type != TopAbs_VERTEX) {
          owner = new DrawnPartOwner(owner, edges); // drawOwnersFrom
        }
        StdSelect_BRepSelectionTool::ComputeSensitive(part, owner, own, deflection, angle, kPointsOnEdge,
                                                      kMaxParameter, meshes);
      }
      std::vector<occ::handle<Select3D_SensitiveEntity>>& picks = made[static_cast<std::size_t>(block)];
      const auto& entities = own->Entities();
      picks.reserve(static_cast<std::size_t>(entities.Length()));
      for (int i = 0; i < entities.Length(); ++i) {
        picks.push_back(entities.Value(i)->BaseSensitive());
      }
      own->ChangeEntities().Clear(); // a selection's end takes the owner from the picks it still has
    } catch (const Standard_Failure&) {
      failed = true;
    } catch (const std::exception&) {
      failed = true;
    }
  });
  if (failed) {
    return false;
  }
  for (const std::vector<occ::handle<Select3D_SensitiveEntity>>& picks : made) {
    for (const occ::handle<Select3D_SensitiveEntity>& pick : picks) {
      selection->Add(pick);
    }
  }
  return true;
}

} // namespace mitcad
