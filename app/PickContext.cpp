// SPDX-License-Identifier: MIT
#include "PickContext.hpp"
#include "view/PickAnswers.hpp"
#include "view/PickOwnParts.hpp"
#include "view/PickTreeBuilder.hpp"
#include "view/ViewTessellation.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <string>
#include <functional>
#include <iterator>
#include <limits>
#include <map>
#include <optional>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <QDebug>
#include <QElapsedTimer>
#include <QString>
#include <QStringList>
#include <QtGlobal>

#include <BRep_Tool.hxx>
#include <BVH_BinaryTree.hxx>
#include <BVH_LinearBuilder.hxx>
#include <BVH_Triangulation.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <Select3D_SensitiveSet.hxx>
#include <SelectBasics_PickResult.hxx>
#include <SelectMgr_FrustumBuilder.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SelectingVolumeManager.hxx>
#include <SelectMgr_SelectionManager.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <SelectMgr_SensitiveEntitySet.hxx>
#include <SelectMgr_SortCriterion.hxx>
#include <gp_GTrsf.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_ViewerSelector3d.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Vec.hxx>

namespace mitcad {
namespace {

// The shape a body's face, edge or vertex owner stands for, or none.
const TopoDS_Shape* ownedShape(const occ::handle<SelectMgr_EntityOwner>& owner) {
  const auto brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (brep.IsNull() || !brep->HasShape()) {
    return nullptr;
  }
  return &brep->Shape();
}

// 0 for a vertex, 1 for an edge, 2 for a face, -1 for anything else.
int dimensionOf(const TopoDS_Shape& shape) {
  switch (shape.ShapeType()) {
  case TopAbs_VERTEX:
    return 0;
  case TopAbs_EDGE:
    return 1;
  case TopAbs_FACE:
    return 2;
  default:
    return -1;
  }
}

// With two edges of a face in reach, the nearer comes first only when it is
// at most this part of the other's distance from the cursor.
constexpr double kNearerEdge = 0.5;
// Two edges of a face in reach are its opposite sides around the cursor (a
// narrow strip's two long edges, mitcad#29) only where the ways from the
// cursor to them, across the line of sight, are more than 135 degrees
// apart: the cosine of that angle, which theirs must stay under. An edge
// that meets the nearest one at a corner on screen is not on the other
// side of the cursor: at a thin sheet's thickness edge, a few pixels long
// on screen, its side faces' long top and bottom edges end within the
// same pixels, and the side face came first unless the cursor was within
// a quarter of the edge's length from it (mitcad#5463).
constexpr double kOppositeCosine = -0.7071;

// Two edges, or two vertices, this near each other in their distance from
// the cursor, in pick widths (under a pixel), lie at one place on screen: a
// box's front corner over its back one in an isometric view, its front edge
// over its back one in a front view. The one nearer the eye comes first
// (transparentPartsFirst, mitcad#7452).
constexpr double kSameOffset = 0.05;

// A face's edge in reach of the cursor (narrowFaceFirst, edgesFirst): its
// offset from the cursor in its pick widths, and the way from the cursor
// to its picked point across the line of sight.
struct EdgeReach {
  TopoDS_Shape shape;
  double offset = 0.0;
  gp_Vec way;
};

// Whether the cursor lies between two opposite edges of a face, not
// clearly nearer one of them, so that the face, narrow there, comes before
// its edges: `edges` are the face's edges in reach, nearest first. Only an
// edge on the other side of the cursor from the nearest one is compared
// with it (kOppositeCosine); where the cursor is on the nearest edge, its
// side is not told and the next edge is compared, as before mitcad#5463.
bool betweenOpposites(const std::vector<EdgeReach>& edges) {
  if (edges.size() < 2) {
    return false;
  }
  const EdgeReach& nearest = edges.front();
  const double nearestLength = nearest.way.Magnitude();
  for (std::size_t i = 1; i < edges.size(); ++i) {
    const EdgeReach& other = edges[i];
    const double lengths = nearestLength * other.way.Magnitude();
    if (lengths <= 0.0 || nearest.way.Dot(other.way) < kOppositeCosine * lengths) {
      return nearest.offset > kNearerEdge * other.offset;
    }
  }
  return false;
}

// How far in front of an edge's or vertex's point a face must lie on its
// line of sight to hide it (mitcad#5209), in mm: the view's occlusion
// tolerance (OcctViewer's kOcclusionTolerance), plus the face mesh's own
// deviation from its surface along that line.
constexpr double kHiddenDepth = 0.01;
// The least cosine of the angle between a face's triangle and the line of
// sight that the mesh's deviation is divided by: a grazing face's mesh
// may lie far along the line from its surface.
constexpr double kLeastFacing = 0.1;
// The most triangles whose boxes and bounding volume trees the pick selector
// keeps between picks (EdgeFirstSelector::meshOf()); past it, the next pick
// starts the cache again.
constexpr int kTreeTriangles = 1000000;
// The most triangles or segments of a face or edge whose search tree is
// built ahead of the picks (buildPickTrees, mitcad#5877): one tree cannot be
// cut into slices, so a larger one is built at the first pick that meets it.
constexpr int kTreeAheadElements = 20000;

// Whether the line from `from` along `along`, for parameters 0 to `reach`,
// passes through the box (with a hair of slack for rounding).
bool lineMeetsBox(const gp_Pnt& from, const gp_Vec& along, const BVH_Vec3d& low, const BVH_Vec3d& high,
                  const double reach) {
  constexpr double kSlack = 1.0e-6;
  const double origin[3] = {from.X(), from.Y(), from.Z()};
  const double direction[3] = {along.X(), along.Y(), along.Z()};
  const double lows[3] = {low.x() - kSlack, low.y() - kSlack, low.z() - kSlack};
  const double highs[3] = {high.x() + kSlack, high.y() + kSlack, high.z() + kSlack};
  double enter = 0.0;
  double leave = reach;
  for (int axis = 0; axis < 3; ++axis) {
    if (std::abs(direction[axis]) <= 1.0e-300) {
      if (origin[axis] < lows[axis] || origin[axis] > highs[axis]) {
        return false;
      }
      continue;
    }
    // (Not `near` and `far`, which Windows headers define away.)
    double first = (lows[axis] - origin[axis]) / direction[axis];
    double last = (highs[axis] - origin[axis]) / direction[axis];
    if (first > last) {
      std::swap(first, last);
    }
    enter = std::max(enter, first);
    leave = std::min(leave, last);
    if (enter > leave) {
      return false;
    }
  }
  return true;
}

bool bounds(const TopoDS_Shape& part, const TopoDS_Shape& whole) {
  for (TopExp_Explorer explorer(whole, part.ShapeType()); explorer.More(); explorer.Next()) {
    if (explorer.Current().IsSame(part)) {
      return true;
    }
  }
  return false;
}

// Whether the owner is its object's whole-shape owner (selection mode 0,
// a body picked as a whole), not one of its faces, edges or vertices.
// Mode 0 has one owner for the whole shape, shared by all its entities.
bool wholeShapeOwner(const occ::handle<SelectMgr_EntityOwner>& owner) {
  if (owner.IsNull() || !owner->HasSelectable()) {
    return false;
  }
  const occ::handle<SelectMgr_Selection>& selection = owner->Selectable()->Selection(0);
  if (selection.IsNull() || selection->Entities().IsEmpty()) {
    return false;
  }
  const occ::handle<SelectMgr_SensitiveEntity>& entity = selection->Entities().First();
  return !entity.IsNull() && !entity->BaseSensitive().IsNull() && entity->BaseSensitive()->OwnerId() == owner;
}

class EdgeFirstSelector : public StdSelect_ViewerSelector3d {
  DEFINE_STANDARD_RTTI_INLINE(EdgeFirstSelector, StdSelect_ViewerSelector3d)

public:
  // Room for `more` objects to come (reserveDisplayed, mitcad#6489).
  void reserveObjects(std::size_t more) {
    myMapOfObjectSensitives.ReSize(static_cast<std::size_t>(myMapOfObjectSensitives.Extent()) + more);
  }

  void SortResult() const override {
    StdSelect_ViewerSelector3d::SortResult();
    // The rules' own time (pickWork(), mitcad#5877), without the trees they
    // build (treeOf()), which PickTreeClock has.
    const OrderingTimer ordering(m_orderingNs);
    m_prioritized = false;
    m_movedAhead = false;
    m_movedFirst = false;
    m_occludersFound = false;
    m_occluders.clear();
    m_hiddenHits.clear();
    m_foundSources.clear();
    m_foundCovers.clear();
    m_foundHides.clear();
    m_foundParts.clear();
    m_foundTransparent.clear();
    m_foundAreas.clear();
    m_transparentRanked.clear();
    m_foundPreferred.clear();
    m_foundLast.clear();
    m_foundAxes.clear();
    m_ownParts.clear();
    m_narrowed.clear();
    if (m_meshTriangles > kTreeTriangles) {
      m_meshes.clear();
      m_meshTriangles = 0;
    }
    // Only a click or the hover has one item to choose; a window takes all.
    // (With nothing picked, the indexes are left over from the last pick.)
    if (mystored.Extent() < 2 ||
        mySelectingVolumeMgr.GetActiveSelectionType() != SelectMgr_SelectionType_Point) {
      if (mystored.Extent() == 1 &&
          mySelectingVolumeMgr.GetActiveSelectionType() == SelectMgr_SelectionType_Point && traceOrder()) {
        logOrder(QStringLiteral("only"));
      }
      return;
    }
    const bool traced = traceOrder();
    if (traced) {
      logOrder(QStringLiteral("OCCT"));
    }
    const auto after = [&](const char* rule) {
      if (traced) {
        logOrder(QString::fromLatin1(rule), 1);
      }
    };
    facesBeforeTheirBody();
    after("facesBeforeTheirBody");
    hiddenBehindSurface();
    after("hiddenBehindSurface");
    ownBeforeAxes();
    after("ownBeforeAxes");
    nearestOnRayFirst();
    after("nearestOnRayFirst");
    coveredFirst();
    after("coveredFirst");
    yieldingBehind();
    after("yieldingBehind");
    narrowFaceFirst();
    after("narrowFaceFirst");
    lastBehind();
    after("lastBehind");
    nearestEdgeOfFaceFirst();
    after("nearestEdgeOfFaceFirst");
    edgesFirst();
    after("edgesFirst");
    behindSeeThroughFirst();
    after("behindSeeThroughFirst");
    transparentPartsFirst();
    after("transparentPartsFirst");
    // Again for the transparent bodies' edges and vertices ranked just now.
    ownBeforeAxes();
    after("ownBeforeAxes, transparent");
    aheadOfAreas();
    after("aheadOfAreas");
    editedSketchFirst();
    after("editedSketchFirst");
    preferredFirst();
    if (traced) {
      logOrder(QStringLiteral("ranked"));
    }
  }

  // pickCost().
  PickCost cost() const {
    PickCost ranked;
    ranked.hits = mystored.Extent();
    ranked.objectsAsked = static_cast<int>(m_foundSources.asked());
    return ranked;
  }

  // pickWork().
  PickWork work() const {
    const PickTreeWork built = PickTreeClock::total();
    PickWork done;
    done.trees = built.trees;
    done.treesNs = built.ns;
    done.orderingNs = m_orderingNs;
    return done;
  }

  // queuePickTrees(): the faces and edges that can be picked now and have
  // no search tree yet. What only one pick met before is in the queue too:
  // while a tree is not built, OCCT computes the whole face's or edge's box
  // again at every pick that comes near it (BVH_PrimitiveSet::Box()).
  void queueTrees() {
    m_treeQueue.clear();
    m_treeNext = 0;
    using Sets = decltype(myMapOfObjectSensitives);
    for (Sets::Iterator it(myMapOfObjectSensitives); it.More(); it.Next()) {
      const occ::handle<SelectMgr_SensitiveEntitySet>& set = it.Value();
      if (set.IsNull()) {
        continue;
      }
      for (int i = 0; i < set->Size(); ++i) {
        const occ::handle<SelectMgr_SensitiveEntity>& entity = set->GetSensitiveById(i);
        if (entity.IsNull() || !entity->IsActiveForSelection() || entity->BaseSensitive().IsNull() ||
            !entity->BaseSensitive()->ToBuildBVH()) {
          continue;
        }
        const auto elements = occ::handle<Select3D_SensitiveSet>::DownCast(entity->BaseSensitive());
        if (!elements.IsNull() && elements->Size() > 0 && elements->Size() <= kTreeAheadElements) {
          m_treeQueue.push_back(elements);
        }
      }
    }
  }

  // buildPickTrees().
  bool buildTrees(const qint64 milliseconds) {
    QElapsedTimer clock;
    clock.start();
    while (m_treeNext < m_treeQueue.size()) {
      const occ::handle<Select3D_SensitiveSet> elements = std::move(m_treeQueue[m_treeNext++]);
      // Taken off the view since (only this handle is left), or met by a
      // pick meanwhile: nothing to build.
      if (elements->GetRefCount() > 1 && elements->ToBuildBVH()) {
        elements->BVH();
      }
      if (clock.elapsed() >= milliseconds && m_treeNext < m_treeQueue.size()) {
        return true;
      }
    }
    m_treeQueue.clear();
    m_treeNext = 0;
    return false;
  }

  // setPickPriority(), pickPrioritized().
  void setPreferred(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> preferred) {
    m_preferred = std::move(preferred);
  }
  bool prioritized() const { return m_prioritized; }
  // setPickLast().
  void setLast(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> last) {
    m_last = std::move(last);
  }
  void setSources(PickSourceResolver resolve) { m_sources = std::move(resolve); }
  void setCovers(PickCoverResolver resolve) { m_covers = std::move(resolve); }
  void setNamer(PickNamer name) { m_namer = std::move(name); }
  // setPickYield().
  void setYield(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> yields,
                std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> over) {
    m_yields = std::move(yields);
    m_over = std::move(over);
  }
  // setPickAhead(), pickMovedAhead().
  void setAhead(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> ahead,
                std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> passed) {
    m_ahead = std::move(ahead);
    m_passed = std::move(passed);
  }
  bool movedAhead() const { return m_movedAhead; }
  // setPickSketchFirst(), pickSketchFirst().
  void setSketchFirst(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> first,
                      std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> passed) {
    m_first = std::move(first);
    m_firstPassed = std::move(passed);
  }
  bool movedFirst() const { return m_movedFirst; }
  // setPickOccluders().
  void setOccluders(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> hides) {
    m_hides = std::move(hides);
  }
  // setPickThrough().
  void setThrough(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> through,
                  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> parts) {
    m_through = std::move(through);
    m_parts = std::move(parts);
  }
  // setPickTransparent().
  void setTransparent(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> transparent,
                      std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> areas,
                      std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> preferred) {
    m_transparent = std::move(transparent);
    m_areas = std::move(areas);
    m_transparentPreferred = std::move(preferred);
  }
  // setPickAxes().
  void setAxes(std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> axes,
               std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> own,
               std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> planes) {
    m_axes = std::move(axes);
    m_own = std::move(own);
    m_planes = std::move(planes);
  }

private:
  // Adds the time from its construction to its destruction to `total`, less
  // what went into search trees meanwhile.
  class OrderingTimer {
  public:
    explicit OrderingTimer(long long& total) : m_total(total), m_treesBefore(PickTreeClock::total().ns) {
      m_clock.start();
    }
    ~OrderingTimer() {
      const long long trees = PickTreeClock::total().ns - m_treesBefore;
      m_total += std::max<long long>(0, m_clock.nsecsElapsed() - trees);
    }
    OrderingTimer(const OrderingTimer&) = delete;
    OrderingTimer& operator=(const OrderingTimer&) = delete;

  private:
    long long& m_total;
    long long m_treesBefore;
    QElapsedTimer m_clock;
  };

  // A triangulation as the lines of sight use it (meshOf(), treeOf()): the
  // box around it, and its triangles in a bounding volume tree, so that a
  // line meets the few near it, not all of a face's thousands. The tree is
  // made when a line first passes through the box.
  struct SightMesh {
    occ::handle<Poly_Triangulation> mesh; // kept, so that its address stays its own
    int nodes = 0;
    int triangles = 0;
    BVH_Vec3d low;
    BVH_Vec3d high;
    occ::handle<BVH_Triangulation<double, 3>> set; // its triangles, in the tree's order
    occ::handle<BVH_Tree<double, 3>> tree;
  };

  // The faces the view draws opaque, found under the cursor (occluders()),
  // of one object and placed alike: their triangles as the view draws them.
  // A line of sight is brought into their coordinates once and left at the
  // box around them all where it passes beside it (mitcad#5877).
  struct Occluders {
    gp_Trsf toWorld; // the object's placement and the faces' own location
    gp_Trsf toLocal;
    TopLoc_Location location;
    occ::handle<Graphic3d_SequenceOfHClipPlane> planes; // the object's own section planes
    const SelectMgr_SelectableObject* source = nullptr; // their body (source()), which they do not hide
    BVH_Vec3d low;
    BVH_Vec3d high;
    std::vector<SightMesh*> faces; // in m_meshes
  };

  // A body's face, edge or vertex hidden behind a surface after the first
  // surface under the cursor that hides (setPickOccluders, mitcad#5209):
  // an opaque body's face, or a whole body by its faces. OCCT ranks hits within both
  // their depth tolerances of each other by their selection priority, an
  // edge before a face, and a tolerance is the entity's pick width in
  // model units (its sensitivity times the size of a pixel there): zoomed
  // out, a pixel covers millimetres, and the edge of a stiffener behind a
  // 5 mm plate came before the plate's face under the cursor and was
  // picked through it; in perspective the stiffener's side face came
  // first. Here each body's face, edge or vertex before the first surface
  // that hides and is not hidden itself, in that surface's layer, is
  // looked at along the line of sight through its own picked point
  // (hiddenFromEye()): one another body's face found under the cursor
  // hides goes right after that first surface, in its order; the others
  // keep their place. A body's own parts behind its faces keep OCCT's
  // order and the rules below (a thin sheet's far side face is picked
  // through its top face where both its edges are in reach). Edges in
  // other layers (drawn over the bodies) are not looked at; nor are sketch
  // curves and points, which later rules order.
  void hiddenBehindSurface() const {
    if (!m_hides) {
      return;
    }
    std::vector<int> order;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      order.push_back(myIndexes(rank));
    }
    // The first surface that hides and is in sight itself (a see-through
    // plane or profile in front keeps its place, and the planes' rules
    // still order it; a face of the body behind, found within the depth
    // tolerances, is hidden like its edges).
    const auto surface = std::find_if(order.begin(), order.end(), [this](const int index) {
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      return surfaceHit(mystored.FindFromIndex(index)) && ownedShape(owner) != nullptr && hidesBehind(owner) &&
             !hiddenHit(index);
    });
    if (surface == order.begin() || surface == order.end()) {
      return;
    }
    const int layer = mystored.FindFromIndex(*surface).ZLayerPosition;
    std::vector<int> kept;
    std::vector<int> hidden;
    for (auto it = order.begin(); it != surface; ++it) {
      const bool behind = mystored.FindFromIndex(*it).ZLayerPosition == layer && hiddenHit(*it);
      (behind ? hidden : kept).push_back(*it);
    }
    if (hidden.empty()) {
      return;
    }
    int rank = myIndexes.Lower();
    for (const int index : kept) {
      myIndexes(rank++) = index;
    }
    myIndexes(rank++) = *surface;
    for (const int index : hidden) {
      myIndexes(rank++) = index;
    }
  }

  // Whether the hit is a body's face, edge or vertex that another body's
  // face under the cursor hides (hiddenFromEye() at its picked point), told once for each
  // pick. A face counts too: zoomed out, the side face of a stiffener
  // behind a plate is within both depth tolerances of the plate's face,
  // and OCCT may rank it first (seen in perspective).
  bool hiddenHit(const int index) const {
    if (const auto known = m_hiddenHits.find(index); known != m_hiddenHits.end()) {
      return known->second;
    }
    const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
    const TopoDS_Shape* shape = ownedShape(owner);
    const int dimension = shape != nullptr ? dimensionOf(*shape) : -1;
    const bool hidden = dimension >= 0 && hiddenFromEye(mystored.FindFromIndex(index).Point, source(owner));
    m_hiddenHits.emplace(index, hidden);
    return hidden;
  }

  // The faces that may hide an edge from the eye: those of the surfaces
  // found under the cursor whose owners hide (setPickOccluders), with a
  // triangulation (the faces the view draws). An owner of a whole body
  // brings all its faces. Found once for each pick, when first needed,
  // without their trees: a body's own faces are usually not tried
  // (hiddenFromEye()), and where all lie on one body none is (mitcad#6083).
  // Gathered by object and place, each face once (mitcad#5877: hundreds of
  // a bearing's faces, each compared with those before it).
  const std::vector<Occluders>& occluders() const {
    if (m_occludersFound) {
      return m_occluders;
    }
    m_occludersFound = true;
    if (!m_hides) {
      return m_occluders;
    }
    // What is in of each object: all its faces, or those named.
    struct Taken {
      bool whole = false;
      std::unordered_set<TopoDS_Shape, TopTools_ShapeMapHasher, TopTools_ShapeMapHasher> faces;
      std::vector<std::size_t> places; // into m_occluders
    };
    std::unordered_map<const SelectMgr_SelectableObject*, Taken> objects;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      if (shape == nullptr || !owner->HasSelectable() || !surfaceHit(mystored.FindFromIndex(index)) ||
          !hidesBehind(owner)) {
        continue;
      }
      const occ::handle<SelectMgr_SelectableObject> object = owner->Selectable();
      Taken& taken = objects[object.get()];
      if (taken.whole) {
        continue;
      }
      if (shape->ShapeType() != TopAbs_FACE) {
        taken.whole = true;
      } else if (!taken.faces.insert(*shape).second) {
        continue;
      }
      for (TopExp_Explorer explorer(*shape, TopAbs_FACE); explorer.More(); explorer.Next()) {
        TopLoc_Location location;
        const occ::handle<Poly_Triangulation>& mesh =
            BRep_Tool::Triangulation(TopoDS::Face(explorer.Current()), location);
        if (mesh.IsNull() || mesh->NbTriangles() == 0) {
          continue;
        }
        SightMesh& face = meshOf(mesh);
        const auto known =
            std::find_if(taken.places.begin(), taken.places.end(), [this, &location](const std::size_t place) {
              return m_occluders[place].location.IsEqual(location);
            });
        if (known != taken.places.end()) {
          Occluders& place = m_occluders[*known];
          place.low = BVH_Vec3d(std::min(place.low.x(), face.low.x()), std::min(place.low.y(), face.low.y()),
                                std::min(place.low.z(), face.low.z()));
          place.high = BVH_Vec3d(std::max(place.high.x(), face.high.x()), std::max(place.high.y(), face.high.y()),
                                 std::max(place.high.z(), face.high.z()));
          place.faces.push_back(&face);
          continue;
        }
        Occluders place;
        place.toWorld = object->Transformation() * location.Transformation();
        place.toLocal = place.toWorld.Inverted();
        place.location = location;
        place.planes = object->ClipPlanes();
        place.source = source(owner);
        place.low = face.low;
        place.high = face.high;
        place.faces.push_back(&face);
        taken.places.push_back(m_occluders.size());
        m_occluders.push_back(std::move(place));
      }
    }
    return m_occluders;
  }

  // The triangulation with the box around its nodes, kept between picks (a
  // list of pick places makes thousands of picks over the same faces), as
  // long as the mesh has the same nodes and triangles.
  SightMesh& meshOf(const occ::handle<Poly_Triangulation>& mesh) const {
    SightMesh& kept = m_meshes[mesh.get()];
    if (!kept.mesh.IsNull() && kept.nodes == mesh->NbNodes() && kept.triangles == mesh->NbTriangles()) {
      return kept;
    }
    SightMesh made;
    made.mesh = mesh;
    made.nodes = mesh->NbNodes();
    made.triangles = mesh->NbTriangles();
    constexpr double kFar = std::numeric_limits<double>::max();
    made.low = BVH_Vec3d(kFar, kFar, kFar);
    made.high = BVH_Vec3d(-kFar, -kFar, -kFar);
    for (int node = 1; node <= made.nodes; ++node) {
      const gp_Pnt at = mesh->Node(node);
      made.low = BVH_Vec3d(std::min(made.low.x(), at.X()), std::min(made.low.y(), at.Y()),
                           std::min(made.low.z(), at.Z()));
      made.high = BVH_Vec3d(std::max(made.high.x(), at.X()), std::max(made.high.y(), at.Y()),
                            std::max(made.high.z(), at.Z()));
    }
    m_meshTriangles += made.triangles;
    kept = std::move(made);
    return kept;
  }

  // Makes the mesh's triangles' bounding volume tree unless it has one. The
  // builder OCCT uses for the faces it picks: whether a line meets one of
  // the triangles does not depend on how they are grouped, and it builds in
  // a fraction of the default one's time.
  void treeOf(SightMesh& face) const {
    if (!face.tree.IsNull()) {
      return;
    }
    const PickTreeTimer timer;
    const occ::handle<BVH_Builder<double, 3>> builder =
        new BVH_LinearBuilder<double, 3>(BVH_Constants_LeafNodeSizeDefault, BVH_Constants_MaxTreeDepth);
    face.set = new BVH_Triangulation<double, 3>(builder);
    BVH::Array<double, 3>::Reserve(face.set->Vertices, face.nodes);
    for (int node = 1; node <= face.nodes; ++node) {
      const gp_Pnt at = face.mesh->Node(node);
      BVH::Array<double, 3>::Append(face.set->Vertices, BVH_Vec3d(at.X(), at.Y(), at.Z()));
    }
    BVH::Array<int, 4>::Reserve(face.set->Elements, face.triangles);
    for (int triangle = 1; triangle <= face.triangles; ++triangle) {
      int n1 = 0;
      int n2 = 0;
      int n3 = 0;
      face.mesh->Triangle(triangle).Get(n1, n2, n3);
      if (n1 < 1 || n2 < 1 || n3 < 1 || n1 > face.nodes || n2 > face.nodes || n3 > face.nodes) {
        continue;
      }
      BVH::Array<int, 4>::Append(face.set->Elements, BVH_Vec4i(n1 - 1, n2 - 1, n3 - 1, 0));
    }
    face.set->MarkDirty();
    face.tree = face.set->BVH();
  }

  // Whether a face of occluders() lies on the line of sight through the
  // point (towards the eye: along the view in an orthographic view, to the
  // eye in a perspective one) nearer the eye than the point by more than
  // kHiddenDepth and its mesh's deviation from its surface along that
  // line, where no section plane cuts it away. The line is exact, not a
  // pixel's square around it, so that whether an edge is hidden does not
  // depend on the zoom: an edge on a face, on a face it touches or on the
  // outline it bounds is not hidden by it; one a few millimetres behind it
  // is, at any zoom. The line meets only the triangles of the tree's boxes
  // it passes through, so a pick costs a few dozen triangle tests, not
  // every triangle of the faces under the cursor for each edge; and only
  // the faces whose own box it passes through get a tree and are looked at
  // (mitcad#5877: over a bearing each of hundreds of edges looked at each
  // of hundreds of faces).
  // Only another body's faces hide (`own` is the point's body, source()):
  // a body's own faces in front of its far side are left to the rules
  // below (a thin sheet's far side face, which the narrow-face rule picks
  // where its edges are both in reach, mitcad#29); with `ownHides` its own
  // faces hide too (nearestEdgeOfFaceFirst, mitcad#5463).
  bool hiddenFromEye(const gp_Pnt& point, const SelectMgr_SelectableObject* own, const bool ownHides = false) const {
    const std::vector<Occluders>& places = occluders();
    if (std::all_of(places.begin(), places.end(),
                    [own, ownHides](const Occluders& place) { return !ownHides && place.source == own; })) {
      return false;
    }
    gp_Vec toEye = gp_Vec(mySelectingVolumeMgr.GetViewRayDirection()).Reversed();
    double reach = std::numeric_limits<double>::infinity();
    const occ::handle<Graphic3d_Camera>& camera = mySelectingVolumeMgr.Camera();
    if (!camera.IsNull() && !camera->IsOrthographic()) {
      toEye = gp_Vec(point, camera->Eye());
      reach = toEye.Magnitude();
      if (reach <= kHiddenDepth) {
        return false;
      }
      toEye /= reach;
    }
    for (const Occluders& place : places) {
      if (!ownHides && place.source == own) {
        continue;
      }
      // The line's parameter is the distance in world units (toEye is a
      // unit vector there), also in the faces' own coordinates.
      const gp_Pnt from = point.Transformed(place.toLocal);
      const gp_Vec along = toEye.Transformed(place.toLocal);
      if (along.Magnitude() <= 1.0e-12 || !lineMeetsBox(from, along, place.low, place.high, reach)) {
        continue;
      }
      for (SightMesh* const face : place.faces) {
        if (lineMeetsBox(from, along, face->low, face->high, reach) &&
            faceHides(*face, place, point, from, along, reach)) {
          return true;
        }
      }
    }
    return false;
  }

  // hiddenFromEye() for one face: `from` and `along` are the point and the
  // line in the face's own coordinates.
  bool faceHides(SightMesh& face, const Occluders& place, const gp_Pnt& point, const gp_Pnt& from, const gp_Vec& along,
                 const double reach) const {
    treeOf(face);
    if (face.tree.IsNull() || face.tree->Length() == 0) {
      return false;
    }
    const double deviation = 2.0 * face.mesh->Deflection();
    const BVH_Tree<double, 3>& tree = *face.tree;
    const auto corner = [&face](const int node) {
      const BVH_Vec3d& at = BVH::Array<double, 3>::Value(face.set->Vertices, node);
      return gp_Pnt(at.x(), at.y(), at.z());
    };
    std::vector<int> nodes(1, 0);
    while (!nodes.empty()) {
      const int node = nodes.back();
      nodes.pop_back();
      if (!lineMeetsBox(from, along, tree.MinPoint(node), tree.MaxPoint(node), reach)) {
        continue;
      }
      if (!tree.IsOuter(node)) {
        nodes.push_back(tree.Child<0>(node));
        nodes.push_back(tree.Child<1>(node));
        continue;
      }
      for (int element = tree.BegPrimitive(node); element <= tree.EndPrimitive(node); ++element) {
        const BVH_Vec4i& triangle = BVH::Array<int, 4>::Value(face.set->Elements, element);
        double at = 0.0;
        double facing = 0.0;
        if (!lineHitsTriangle(from, along, corner(triangle.x()), corner(triangle.y()), corner(triangle.z()), at,
                              facing)) {
          continue;
        }
        const gp_Pnt hit = from.Translated(along * at).Transformed(place.toWorld);
        const double distance = point.Distance(hit);
        if (distance <= kHiddenDepth + deviation / std::max(facing, kLeastFacing) || distance >= reach ||
            clippedAway(hit, place.planes)) {
          continue;
        }
        return true;
      }
    }
    return false;
  }

  // Where the line from `from` along `along` passes through the triangle
  // a, b, c beyond `from` (Moeller and Trumbore): its parameter `at` and
  // the cosine of the angle between the line and the triangle's normal.
  static bool lineHitsTriangle(const gp_Pnt& from, const gp_Vec& along, const gp_Pnt& a, const gp_Pnt& b,
                               const gp_Pnt& c, double& at, double& facing) {
    constexpr double kOnBorder = 1.0e-9; // a hair beyond the triangle's sides counts
    const gp_Vec ab(a, b);
    const gp_Vec ac(a, c);
    const gp_Vec normal = ab.Crossed(ac);
    const double area = normal.Magnitude();
    const double length = along.Magnitude();
    if (!(area > 0.0) || !(length > 0.0)) {
      return false;
    }
    const gp_Vec p = along.Crossed(ac);
    const double det = ab.Dot(p);
    if (std::abs(det) <= 1.0e-12 * area * length) {
      return false; // along the triangle's plane
    }
    const gp_Vec ap(a, from);
    const double u = ap.Dot(p) / det;
    if (u < -kOnBorder || u > 1.0 + kOnBorder) {
      return false;
    }
    const gp_Vec q = ap.Crossed(ab);
    const double v = along.Dot(q) / det;
    if (v < -kOnBorder || u + v > 1.0 + kOnBorder) {
      return false;
    }
    at = ac.Dot(q) / det;
    facing = std::abs(normal.Dot(along)) / (area * length);
    return at > 0.0;
  }

  // Whether a section's plane (the object's own, and the view's unless the
  // object's override them) cuts the point away.
  bool clippedAway(const gp_Pnt& point, const occ::handle<Graphic3d_SequenceOfHClipPlane>& own) const {
    const NCollection_Vec4<double> at(point.X(), point.Y(), point.Z(), 1.0);
    const auto outside = [&at](const occ::handle<Graphic3d_SequenceOfHClipPlane>& planes) {
      for (Graphic3d_SequenceOfHClipPlane::Iterator it(planes); it.More(); it.Next()) {
        const occ::handle<Graphic3d_ClipPlane>& plane = it.Value();
        if (!plane.IsNull() && plane->IsOn() && plane->ProbePoint(at) == Graphic3d_ClipState_Out) {
          return true;
        }
      }
      return false;
    };
    const bool overridden = !own.IsNull() && own->ToOverrideGlobal();
    return outside(own) || (!overridden && outside(mySelectingVolumeMgr.ViewClipping()));
  }

  // The width in device pixels of the square around the cursor in which
  // nearestOnRayFirst() tries the surfaces again: a pixel on each side.
  static constexpr int kRayWidth = 2;

  // A body's face before the body picked as a whole where both are under
  // the cursor (mitcad#4102): an input that takes faces and bodies
  // (Unstitch, Reverse Normal, Shell, Fair Surface) activates both on the
  // body's object. OCCT ranks hits at the same depth by their selection
  // priority: a face's is 5, a whole solid's or compound's 4, so the face
  // came first there, but a whole shell's (a surface body) is 5 too, and
  // with the same triangles found for both, no criterion told them apart:
  // the sort put the face first on some faces and the body on others, so a
  // plain click on such a face took the whole body. Here the first face of
  // the same object after its whole-body owner (the nearest one: OCCT
  // ordered them by depth) goes in front of it, unless a face of that body
  // (its own or a selection overlay's) already precedes it. Where the
  // input refuses that face, the filter passes on to the body as before;
  // the body is otherwise taken by its Browser row. The rules below then
  // put the face's edges and vertices in reach before it (mitcad#29), as
  // for a solid's face.
  void facesBeforeTheirBody() const {
    std::vector<int> order;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      order.push_back(myIndexes(rank));
    }
    const auto isFace = [](const occ::handle<SelectMgr_EntityOwner>& owner) {
      const TopoDS_Shape* shape = ownedShape(owner);
      return shape != nullptr && shape->ShapeType() == TopAbs_FACE && !wholeShapeOwner(owner);
    };
    bool moved = false;
    for (std::size_t i = 0; i < order.size(); ++i) {
      const occ::handle<SelectMgr_EntityOwner>& whole = mystored.FindKey(order[i]);
      if (!wholeShapeOwner(whole)) {
        continue;
      }
      const SelectMgr_SelectableObject* wholeSource = source(whole);
      const bool faceFirst = std::any_of(order.begin(), order.begin() + static_cast<std::ptrdiff_t>(i),
                                         [&](const int index) {
                                           const occ::handle<SelectMgr_EntityOwner>& other = mystored.FindKey(index);
                                           return isFace(other) && source(other) == wholeSource;
                                         });
      if (faceFirst) {
        continue;
      }
      for (std::size_t j = i + 1; j < order.size(); ++j) {
        const occ::handle<SelectMgr_EntityOwner>& part = mystored.FindKey(order[j]);
        if (part->Selectable() != whole->Selectable() || !isFace(part)) {
          continue;
        }
        const auto from = order.begin() + static_cast<std::ptrdiff_t>(i);
        const auto at = order.begin() + static_cast<std::ptrdiff_t>(j);
        std::rotate(from, at, std::next(at));
        moved = true;
        ++i; // past the whole-body owner, now right after its face
        break;
      }
    }
    if (moved) {
      int rank = myIndexes.Lower();
      for (const int index : order) {
        myIndexes(rank++) = index;
      }
    }
  }

  // The surface actually under the cursor before one only within its pick
  // width (mitcad#3583). OCCT finds a surface (a face, a body by its faces)
  // within the whole square of its pick width around the cursor, and one
  // only beside the cursor gets the depth of its nearest point to the
  // cursor's ray. Where a cylinder hides part of a cube's face, a click on
  // the face that shows, within that width of the cylinder's outline, got
  // the cylinder: its outline lies nearer the eye than the face under the
  // cursor (or within both depth tolerances, where OCCT does not compare
  // the depths of surfaces turned more than 60 degrees apart and the
  // nearer geometric center decides). When the first item is a surface,
  // the surfaces are tried again in a square kRayWidth device pixels wide.
  // Where neither the first nor another surface of its body (a selection
  // overlay counts as its body, setPickSources) is found there, the
  // nearest surface of another body of the same layer found there comes
  // first. The body under the cursor keeps its order: a wall's front face
  // first beside a door's jamb of the same wall, which is under the
  // cursor, stays first, not the slab seen through the door. Depths found
  // in the square are not compared: within a pixel of a crease (a wall's
  // foot on a slab) the slab in front reaches a few pixels' depth nearer
  // than the wall under the cursor. Edges and vertices keep their wider
  // reach: the rules below then put the edges of the face now first
  // before it.
  void nearestOnRayFirst() const {
    if (!mySelectingVolumeMgr.IsScalableActiveVolume()) {
      return;
    }
    const int first = myIndexes.Lower();
    const int firstIndex = myIndexes(first);
    const SelectMgr_SortCriterion& firstHit = mystored.FindFromIndex(firstIndex);
    QString trace; // MITCAD_LOG_PICK_RAY
    const bool logged = logRay() && m_namer;
    const auto named = [this](const int index) {
      return QString::fromStdString(m_namer(mystored.FindKey(index)));
    };
    const auto note = [&](const int index, const std::optional<double>& onRay, const QString& what) {
      if (!logged) {
        return;
      }
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      trace += QStringLiteral("%1%2 (depth %3, tolerance %4, on the ray %5, layer %6) %7")
                   .arg(trace.isEmpty() ? QString() : QStringLiteral("; "), named(index))
                   .arg(hit.Depth, 0, 'g', 6)
                   .arg(hit.Tolerance, 0, 'g', 3)
                   .arg(!onRay ? QStringLiteral("unknown") : QString::number(*onRay, 'g', 6))
                   .arg(hit.ZLayerPosition)
                   .arg(what);
    };
    const auto flush = [&](const QString& end) {
      if (logged) {
        qDebug().noquote() << QStringLiteral("Pick ray: %1 -> %2").arg(trace, end);
      }
    };
    if (!surfaceHit(firstHit)) {
      if (logged) {
        trace = named(firstIndex);
        flush(QStringLiteral("first not a surface"));
      }
      return;
    }
    const std::optional<double> firstDepth = depthOnRay(mystored.FindKey(firstIndex));
    note(firstIndex, firstDepth, QStringLiteral("first"));
    if (!firstDepth) {
      flush(QStringLiteral("kept"));
      return;
    }
    const SelectMgr_SelectableObject* firstSource = source(mystored.FindKey(firstIndex));
    // The first one's body under the cursor: the first item, or another
    // surface of its body found in the square.
    bool bodyFound = std::isfinite(*firstDepth);
    for (int rank = first + 1; rank <= myIndexes.Upper() && !bodyFound; ++rank) {
      const int index = myIndexes(rank);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      if (!surfaceHit(hit) || hit.ZLayerPosition != firstHit.ZLayerPosition ||
          source(mystored.FindKey(index)) != firstSource) {
        continue;
      }
      const std::optional<double> depth = depthOnRay(mystored.FindKey(index));
      note(index, depth, QStringLiteral("of the first one's body"));
      // Not told here (a transform persistence): left to OCCT's order.
      bodyFound = !depth || std::isfinite(*depth);
    }
    if (bodyFound) {
      flush(QStringLiteral("kept: its body is under the cursor"));
      return;
    }
    int bestRank = -1;
    double bestDepth = std::numeric_limits<double>::infinity();
    for (int rank = first + 1; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      if (!surfaceHit(hit) || hit.ZLayerPosition != firstHit.ZLayerPosition ||
          source(mystored.FindKey(index)) == firstSource) {
        if (logged && !(surfaceHit(hit) && source(mystored.FindKey(index)) == firstSource)) {
          note(index, std::nullopt,
               !surfaceHit(hit) ? QStringLiteral("not a surface") : QStringLiteral("another layer"));
        }
        continue;
      }
      const std::optional<double> depth = depthOnRay(mystored.FindKey(index));
      note(index, depth, QStringLiteral("tried"));
      if (!depth || !std::isfinite(*depth)) {
        continue;
      }
      if (*depth < bestDepth) {
        bestDepth = *depth;
        bestRank = rank;
      }
    }
    if (bestRank < 0) {
      flush(QStringLiteral("kept: nothing else under the cursor"));
      return;
    }
    const int bestIndex = myIndexes(bestRank);
    for (int rank = bestRank; rank > first; --rank) {
      myIndexes(rank) = myIndexes(rank - 1);
    }
    myIndexes(first) = bestIndex;
    flush(logged ? QStringLiteral("moved %1 first").arg(named(first)) : QString());
  }

  static bool logRay() {
    static const bool on = qEnvironmentVariableIsSet("MITCAD_LOG_PICK_RAY") &&
                           qEnvironmentVariable("MITCAD_LOG_PICK_RAY") != QLatin1String("0");
    return on;
  }

  // MITCAD_LOG_PICK_ORDER="x,y;x,y" (device pixels of the view, as OCCT
  // gets the cursor): a pick within 3 pixels of one of those places logs
  // its hits in OCCT's order, the first one after each rule, and the
  // ranked order (mitcad#5463), so that a send-back run shows which rule
  // put what first. Other picks (the thousands of a pick places list) are
  // not logged.
  bool traceOrder() const {
    static const std::vector<gp_Pnt2d> places = [] {
      std::vector<gp_Pnt2d> found;
      const QString text = qEnvironmentVariable("MITCAD_LOG_PICK_ORDER");
      for (const QString& place : text.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
        const QStringList xy = place.split(QLatin1Char(','));
        bool okX = false;
        bool okY = false;
        const double x = xy.size() == 2 ? xy.at(0).toDouble(&okX) : 0.0;
        const double y = xy.size() == 2 ? xy.at(1).toDouble(&okY) : 0.0;
        if (okX && okY) {
          found.emplace_back(x, y);
        }
      }
      return found;
    }();
    if (places.empty() || !m_namer) {
      return false;
    }
    const gp_Pnt2d cursor = mySelectingVolumeMgr.GetMousePosition();
    return std::any_of(places.begin(), places.end(),
                       [&cursor](const gp_Pnt2d& place) { return place.Distance(cursor) <= 3.0; });
  }

  // traceOrder()'s line: the first `count` hits (all with 0) in the
  // current order, each with its layer, depth, tolerance and offset from
  // the cursor in its pick widths.
  void logOrder(const QString& when, const int count = 0) const {
    QString text;
    int shown = 0;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper() && (count == 0 || shown < count); ++rank, ++shown) {
      const int index = myIndexes(rank);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      text += QStringLiteral("%1%2 (layer %3, depth %4, tolerance %5, offset %6%7)")
                  .arg(text.isEmpty() ? QString() : QStringLiteral("; "),
                       QString::fromStdString(m_namer(mystored.FindKey(index))))
                  .arg(hit.ZLayerPosition)
                  .arg(hit.Depth, 0, 'g', 6)
                  .arg(hit.Tolerance, 0, 'g', 3)
                  .arg(cursorOffset(hit), 0, 'g', 3)
                  .arg(surfaceHit(hit) ? QStringLiteral(", surface") : QString());
    }
    const gp_Pnt2d cursor = mySelectingVolumeMgr.GetMousePosition();
    qDebug().noquote() << QStringLiteral("Pick order at %1,%2 %3: %4")
                              .arg(cursor.X(), 0, 'f', 1)
                              .arg(cursor.Y(), 0, 'f', 1)
                              .arg(when, text.isEmpty() ? QStringLiteral("nothing") : text);
  }

  // A hit on a surface (a triangle of a face): one with the surface's normal.
  static bool surfaceHit(const SelectMgr_SortCriterion& hit) {
    return hit.Normal.Modulus() > 0.0f && !hit.Entity.IsNull();
  }

  // The nearest depth at which the owner's active entities are found in a
  // square kRayWidth device pixels wide around the cursor, as OCCT finds
  // them (its object's placement, an entity's own location and the clip
  // planes as there); infinite where none is. None where that cannot be
  // told here: an object or entity drawn with a transform persistence (the
  // view cube, labels), whose frustum OCCT computes from the camera.
  std::optional<double> depthOnRay(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    const occ::handle<SelectMgr_SelectableObject> object = owner->Selectable();
    if (object.IsNull() || !object->TransformPersistence().IsNull()) {
      return std::nullopt;
    }
    const occ::handle<SelectMgr_SensitiveEntitySet>* set = myMapOfObjectSensitives.Seek(object);
    if (set == nullptr || set->IsNull()) {
      return std::nullopt;
    }
    gp_GTrsf inverse;
    if (object->HasTransformation()) {
      inverse = object->InversedTransformation();
    }
    const occ::handle<Graphic3d_SequenceOfHClipPlane>& planes = object->ClipPlanes();
    const bool ownPlanes = !planes.IsNull() && !planes->IsEmpty();
    const auto narrowed = [&](const gp_GTrsf& transform) {
      SelectMgr_SelectingVolumeManager narrow = mySelectingVolumeMgr.ScaleAndTransform(kRayWidth, transform, nullptr);
      if (ownPlanes) {
        narrow.SetViewClipping(planes->ToOverrideGlobal() ? occ::handle<Graphic3d_SequenceOfHClipPlane>()
                                                          : mySelectingVolumeMgr.ViewClipping(),
                               planes, &mySelectingVolumeMgr);
      } else {
        narrow.SetViewClipping(mySelectingVolumeMgr);
      }
      return narrow;
    };
    // The object's square, made once for a pick: a body's faces have no
    // location of their own, and hundreds of one body's may be tried
    // (mitcad#5877). Only the owner's own entities are gone through.
    std::optional<SelectMgr_SelectingVolumeManager>& objectNarrow = m_narrowed[object.get()];
    double depth = std::numeric_limits<double>::infinity();
    bool told = true;
    const auto ownerOf = [set](const int i) -> const SelectMgr_EntityOwner* {
      const occ::handle<SelectMgr_SensitiveEntity>& entity = (*set)->GetSensitiveById(i);
      if (entity.IsNull() || !entity->IsActiveForSelection() || entity->BaseSensitive().IsNull()) {
        return nullptr;
      }
      return entity->BaseSensitive()->OwnerId().get();
    };
    m_ownParts.each(object.get(), owner.get(), (*set)->Size(), ownerOf, [&](const int i) {
      const occ::handle<Select3D_SensitiveEntity>& sensitive = (*set)->GetSensitiveById(i)->BaseSensitive();
      if (!sensitive->TransformPersistence().IsNull()) {
        told = false;
        return false;
      }
      // Matches() leaves the entity's last found element as found here; the
      // view reads none of it (a face is highlighted whole).
      SelectBasics_PickResult result;
      bool found = false;
      if (sensitive->HasInitLocation()) {
        SelectMgr_SelectingVolumeManager narrow = narrowed(sensitive->InvInitLocation() * inverse);
        found = sensitive->Matches(narrow, result);
      } else {
        if (!objectNarrow) {
          objectNarrow = narrowed(inverse);
        }
        found = sensitive->Matches(*objectNarrow, result);
      }
      if (found) {
        depth = std::min(depth, result.Depth());
      }
      return true;
    });
    if (!told) {
      return std::nullopt;
    }
    return depth;
  }

  // The design's own curves, edges, points and vertices before an axis they
  // lie on (setPickAxes, mitcad#7716). A line drawn on an origin axis has
  // the axis's pick width and depth, so OCCT's order between them fell to
  // rounding: the line at one zoom, the axis at another; a construction
  // curve, whose priority is lower, lost each tie. Told by where they lie,
  // not by the order: each own item found on the axis (liesOnAxis()) goes in
  // front of it, and of the origin's and construction planes right before
  // it: they are see-through, and an origin plane stands in front of an axis
  // from most directions (XZ before Y in the default view; from the top XZ
  // and YZ edge-on over X and Y), so it took the click on a line seen
  // through it. A face, a region or another edge between them stops it: what
  // that hides or outranks stays behind the plane too. The own items keep
  // their order; everything else keeps its place,
  // so an axis in front of or behind an own line stays there. A body's part
  // hidden behind another body stays behind the axis, and so does one put
  // last (a transparent body's, until transparentPartsFirst() ranked it).
  void ownBeforeAxes() const {
    if (!m_axes || !m_own) {
      return;
    }
    std::vector<int> order;
    std::vector<int> axes;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      order.push_back(index);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      if (m_foundAxes.of(owner->Selectable().get(), [this, &owner] { return m_axes(owner); })) {
        axes.push_back(index);
      }
    }
    bool moved = false;
    for (const int axis : axes) {
      const std::optional<gp_Dir> along = lineDirection(mystored.FindKey(axis));
      if (!along) {
        continue;
      }
      for (std::size_t j = 1; j < order.size(); ++j) {
        const int index = order[j];
        if (index == axis || !liesOnAxis(index, axis, *along) || !ownInSight(index)) {
          continue;
        }
        const int layer = mystored.FindFromIndex(index).ZLayerPosition;
        const auto at = order.begin() + static_cast<std::ptrdiff_t>(j);
        auto to = std::find(order.begin(), at, axis);
        while (to != order.begin() && isPlane(*std::prev(to), layer)) {
          --to;
        }
        if (to != at) {
          std::rotate(to, at, std::next(at));
          moved = true;
        }
      }
    }
    if (moved) {
      int rank = myIndexes.Lower();
      for (const int index : order) {
        myIndexes(rank++) = index;
      }
    }
  }

  // The direction of an axis's line where it is drawn: its edge's, turned as
  // its object is (a size on the screen scales it, which turns nothing).
  static std::optional<gp_Dir> lineDirection(const occ::handle<SelectMgr_EntityOwner>& axis) {
    const TopoDS_Shape* shape = ownedShape(axis);
    if (shape == nullptr) {
      return std::nullopt;
    }
    const TopExp_Explorer edge(*shape, TopAbs_EDGE);
    if (!edge.More()) {
      return std::nullopt;
    }
    TopoDS_Vertex start;
    TopoDS_Vertex end;
    TopExp::Vertices(TopoDS::Edge(edge.Current()), start, end);
    if (start.IsNull() || end.IsNull()) {
      return std::nullopt;
    }
    gp_Vec along(BRep_Tool::Pnt(start), BRep_Tool::Pnt(end));
    if (axis->Selectable()->HasTransformation()) {
      along.Transform(axis->Selectable()->Transformation());
    }
    if (along.Magnitude() <= 1.0e-12) {
      return std::nullopt;
    }
    return gp_Dir(along);
  }

  // Whether the item found lies on the axis found, in the model and on the
  // screen, within kSameOffset (under a pixel): its picked point on the
  // axis's line, and as near the cursor as the axis is, so that past the
  // line's end the axis is picked. A point or vertex on the axis has no
  // length to be past: it is found within its pick width, as over an edge.
  bool liesOnAxis(const int index, const int axis, const gp_Dir& along) const {
    const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
    const SelectMgr_SortCriterion& axisHit = mystored.FindFromIndex(axis);
    if (hit.ZLayerPosition != axisHit.ZLayerPosition) {
      return false; // drawn over the model (a joint's frame)
    }
    const double same = kSameOffset * axisHit.Tolerance;
    if (gp_Vec(axisHit.Point, hit.Point).Crossed(gp_Vec(along)).Magnitude() > same) {
      return false;
    }
    const TopoDS_Shape* shape = ownedShape(mystored.FindKey(index));
    return (shape != nullptr && dimensionOf(*shape) == 0) ||
           wayTo(hit).Magnitude() <= wayTo(axisHit).Magnitude() + same;
  }

  // Whether the item is the design's own geometry (setPickAxes) that may go
  // before an axis: not put last, and not hidden behind another body.
  bool ownInSight(const int index) const {
    const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
    if (!m_own(owner) || (m_last && goesLast(owner) && m_transparentRanked.count(index) == 0)) {
      return false;
    }
    return !(m_parts && bodyPart(owner) && hiddenHit(index));
  }

  // Whether the item is a plane (setPickAxes) drawn in the layer.
  bool isPlane(const int index, const int layer) const {
    return m_planes && mystored.FindFromIndex(index).ZLayerPosition == layer && m_planes(mystored.FindKey(index));
  }

  // The edited sketch's curves and points under the cursor moved in front
  // of the first other item of the model (a boss's top edge over a curve
  // of the face's outline in the top view, mitcad#2729). Last before the
  // active component's preference, so that the edge rules above, which
  // order a body's own items, cannot put a body's edge back in front.
  void editedSketchFirst() const {
    if (m_first && m_firstPassed) {
      m_movedFirst = moveInFront(m_firstPassed, m_first);
    }
  }

  // The owners `over` behind the first yielding one (a sketch point on a
  // body's corner, mitcad#869) moved in front of it, in their order; the
  // rest after them keep theirs.
  void yieldingBehind() const {
    if (m_yields && m_over) {
      moveInFront(m_yields, m_over);
    }
  }

  // The sketch regions on offer behind the first face, body or plane under
  // the cursor (a region inside a body, mitcad#1222) moved in front of it.
  void aheadOfAreas() const {
    if (m_ahead && m_passed) {
      m_movedAhead = moveInFront(m_passed, m_ahead);
    }
  }

  // The owners `over` behind the first owner that `yields` moved in front
  // of it, in their order; the rest after them keep theirs. Whether any
  // moved.
  bool moveInFront(const std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)>& yields,
                   const std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)>& over) const {
    std::vector<int> order;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      order.push_back(myIndexes(rank));
    }
    const auto first = std::find_if(order.begin(), order.end(),
                                    [this, &yields](const int index) { return yields(mystored.FindKey(index)); });
    if (first == order.end()) {
      return false;
    }
    std::vector<int> moved;
    std::vector<int> rest;
    for (auto it = first; it != order.end(); ++it) {
      (over(mystored.FindKey(*it)) ? moved : rest).push_back(*it);
    }
    if (moved.empty()) {
      return false;
    }
    int rank = myIndexes.Lower() + static_cast<int>(std::distance(order.begin(), first));
    for (const int index : moved) {
      myIndexes(rank++) = index;
    }
    for (const int index : rest) {
      myIndexes(rank++) = index;
    }
    return true;
  }

  // The owners put last (construction planes while a placement input takes
  // picks, mitcad#656) behind the others, each group in its order.
  void lastBehind() const {
    if (!m_last) {
      return;
    }
    std::vector<int> front;
    std::vector<int> behind;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      (goesLast(mystored.FindKey(index)) ? behind : front).push_back(index);
    }
    if (front.empty() || behind.empty()) {
      return;
    }
    int rank = myIndexes.Lower();
    for (const int index : front) {
      myIndexes(rank++) = index;
    }
    for (const int index : behind) {
      myIndexes(rank++) = index;
    }
  }

  // A selection overlay before the previewed body it covers (setPickCovers),
  // where it lies no farther than that body's first hit; the moved hits keep
  // their order. The rules below then rank its edges before its face.
  void coveredFirst() const {
    if (!m_covers) {
      return;
    }
    std::vector<int> order;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      order.push_back(myIndexes(rank));
    }
    bool moved = false;
    for (std::size_t i = 1; i < order.size(); ++i) {
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(order[i]);
      const SelectMgr_SelectableObject* covered =
          m_foundCovers.of(owner->Selectable().get(), [this, &owner] { return m_covers(owner); });
      if (covered == nullptr) {
        continue;
      }
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(order[i]);
      for (std::size_t j = 0; j < i; ++j) {
        const auto& bodyOwner = mystored.FindKey(order[j]);
        if (bodyOwner->Selectable().get() != covered) {
          continue;
        }
        const SelectMgr_SortCriterion& bodyHit = mystored.FindFromIndex(order[j]);
        const TopoDS_Shape* face = ownedShape(mystored.FindKey(order[i]));
        const TopoDS_Shape* side = ownedShape(bodyOwner);
        // A side seen edge-on can be hit within the pick width far in
        // front of the actual ray hit on a narrow selected face.
        const bool besideSide = face && face->ShapeType() == TopAbs_FACE && hit.Normal.Modulus() > 0.0f &&
            !edgeOn(hit) && cursorOffset(hit) <= 1.0e-6 &&
            side && side->ShapeType() == TopAbs_FACE && edgeOn(bodyHit);
        if (hit.ZLayerPosition >= bodyHit.ZLayerPosition &&
            (besideSide || hit.Depth - bodyHit.Depth <= hit.Tolerance + bodyHit.Tolerance)) {
          const auto from = order.begin() + static_cast<std::ptrdiff_t>(j);
          const auto at = order.begin() + static_cast<std::ptrdiff_t>(i);
          std::rotate(from, at, std::next(at));
          moved = true;
        }
        break;
      }
    }
    if (moved) {
      int rank = myIndexes.Lower();
      for (const int index : order) {
        myIndexes(rank++) = index;
      }
    }
  }

  // The preferred owners (the active component's, mitcad#420) before the
  // others, each in their order; m_prioritized when one went before a
  // nearer other one. A transparent body's edges and vertices that
  // transparentPartsFirst() ranked have an answer of their own: its object's
  // is no, for its faces.
  void preferredFirst() const {
    if (!m_preferred) {
      return;
    }
    const auto isPreferred = [this](const int index) {
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      return m_transparentPreferred && m_transparentRanked.count(index) != 0 ? m_transparentPreferred(owner)
                                                                            : goesFirst(owner);
    };
    std::vector<int> preferred;
    std::vector<int> others;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      (isPreferred(index) ? preferred : others).push_back(index);
    }
    if (preferred.empty() || others.empty() || myIndexes(myIndexes.Lower()) == preferred.front()) {
      return;
    }
    int rank = myIndexes.Lower();
    for (const int index : preferred) {
      myIndexes(rank++) = index;
    }
    for (const int index : others) {
      myIndexes(rank++) = index;
    }
    m_prioritized = true;
  }

  // The object the owner's body is picked as (setPickSources), asked once
  // for each object in a pick (PickAnswers, mitcad#6227): the rules ask for
  // each hit, narrowFaceFirst() for each hit of each face.
  const SelectMgr_SelectableObject* source(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    const SelectMgr_SelectableObject* object = owner->Selectable().get();
    return m_sources ? m_foundSources.of(object, [this, &owner] { return m_sources(owner); }) : object;
  }

  // Whether the owner's object hides what lies behind it (setPickOccluders),
  // goes first (setPickPriority) or last (setPickLast): asked once for each
  // object in a pick too, as the answers are the object's (mitcad#5877).
  bool hidesBehind(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_foundHides.of(owner->Selectable().get(), [this, &owner] { return m_hides(owner); });
  }
  bool goesFirst(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_foundPreferred.of(owner->Selectable().get(), [this, &owner] { return m_preferred(owner); });
  }
  bool goesLast(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_foundLast.of(owner->Selectable().get(), [this, &owner] { return m_last(owner); });
  }

  double cursorOffset(const SelectMgr_SortCriterion& hit) const {
    const gp_Vec toHit(mySelectingVolumeMgr.GetNearPickedPnt(), hit.Point);
    const double distance = toHit.Crossed(gp_Vec(mySelectingVolumeMgr.GetViewRayDirection())).Magnitude();
    return hit.Tolerance > 0.0 ? distance / hit.Tolerance : distance;
  }

  // The way from the cursor's ray to the hit's point, across the line of
  // sight (cursorOffset() measures its length).
  gp_Vec wayTo(const SelectMgr_SortCriterion& hit) const {
    const gp_Vec toHit(mySelectingVolumeMgr.GetNearPickedPnt(), hit.Point);
    const gp_Vec ray(mySelectingVolumeMgr.GetViewRayDirection());
    return toHit - ray * toHit.Dot(ray);
  }

  bool edgeOn(const SelectMgr_SortCriterion& hit) const {
    const gp_Vec normal(hit.Normal.x(), hit.Normal.y(), hit.Normal.z());
    return normal.Magnitude() > 0.0 &&
        std::abs(normal.Dot(gp_Vec(mySelectingVolumeMgr.GetViewRayDirection()))) <= 1e-6 * normal.Magnitude();
  }

  void narrowFaceFirst() const {
    const int first = myIndexes.Lower();
    const int nearestIndex = myIndexes(first);
    const auto& nearest = mystored.FindKey(nearestIndex);
    const TopoDS_Shape* nearestShape = ownedShape(nearest);
    if (!nearestShape) { return; }
    const auto& edgeHit = mystored.FindFromIndex(nearestIndex);
    const bool nearestEdge = nearestShape->ShapeType() == TopAbs_EDGE;
    if (!nearestEdge && (nearestShape->ShapeType() != TopAbs_FACE || !edgeOn(edgeHit))) { return; }
    const auto* nearestSource = source(nearest);
    int bestRank = -1;
    double bestOffset = std::numeric_limits<double>::infinity();
    // The edges of the first item's body under the cursor, found once, not
    // again for each of its faces there (mitcad#5721).
    std::vector<int> bodyEdges;
    for (int rank = first; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const auto& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      if (shape && shape->ShapeType() == TopAbs_EDGE && source(owner) == nearestSource) {
        bodyEdges.push_back(index);
      }
    }
    // On a flat strip OCCT can put an edge first even at the face's
    // centre. Apply the same opposing-edge rule before promoting edges;
    // a face below a selected edge's layer must not take its removal click.
    for (int faceRank = first + 1; faceRank <= myIndexes.Upper(); ++faceRank) {
      const int faceIndex = myIndexes(faceRank);
      const auto& faceOwner = mystored.FindKey(faceIndex);
      const TopoDS_Shape* face = ownedShape(faceOwner);
      const auto& faceHit = mystored.FindFromIndex(faceIndex);
      if (!face || face->ShapeType() != TopAbs_FACE || source(faceOwner) != nearestSource ||
          faceHit.ZLayerPosition < edgeHit.ZLayerPosition || edgeOn(faceHit) ||
          (nearestEdge && (!onSurface(edgeHit, faceHit) || !bounds(*nearestShape, *face)))) { continue; }
      std::vector<EdgeReach> edges;
      bool sharesBoundary = nearestEdge;
      for (const int index : bodyEdges) {
        const TopoDS_Shape* shape = ownedShape(mystored.FindKey(index));
        const auto& hit = mystored.FindFromIndex(index);
        if (!onSurface(hit, faceHit) || !bounds(*shape, *face) ||
            std::any_of(edges.begin(), edges.end(), [&](const EdgeReach& edge) { return edge.shape.IsSame(*shape); })) {
          continue;
        }
        sharesBoundary = sharesBoundary || bounds(*shape, *nearestShape);
        edges.push_back({*shape, cursorOffset(hit), wayTo(hit)});
      }
      std::sort(edges.begin(), edges.end(), [](const EdgeReach& a, const EdgeReach& b) { return a.offset < b.offset; });
      // Only opposite edges make the face narrow here: at a corner the
      // nearer edge keeps its place (mitcad#5463).
      if (!sharesBoundary || !betweenOpposites(edges)) { continue; }
      // An edge-on side face may also lie within its pick tolerance.
      // Prefer the face actually under the cursor over that margin hit.
      const double offset = cursorOffset(faceHit);
      if (offset < bestOffset) { bestOffset = offset; bestRank = faceRank; }
    }
    if (bestRank >= 0) {
      const int faceIndex = myIndexes(bestRank);
      for (int rank = bestRank; rank > first; --rank) { myIndexes(rank) = myIndexes(rank - 1); }
      myIndexes(first) = faceIndex;
    }
  }

  // Of the edges of the face in front, the one nearest the cursor first
  // (mitcad#5463). OCCT ranks edges whose depths lie within both their
  // tolerances by depth alone: where an edge comes first, another edge of
  // the same face nearer the cursor came after it whenever it lay farther
  // from the eye. A thin sheet's thickness edge a few pixels long, at a
  // notch's back corner or anywhere its side face's long top edge ends
  // within reach, lost to that top edge even with the cursor on it. Where
  // the first item is a body's edge, the first face of the same body and
  // layer that it bounds (the face in front) is looked at: its other edges
  // found on it, in the same layer and not put last, come first where one
  // is nearer the cursor than the first edge, the nearest of them. Only
  // edges of that face count, so an edge behind the body (its far side's)
  // keeps its place; a face first is left to edgesFirst(), which already
  // ranks its edges by their distance from the cursor. An edge that meets
  // the first edge at a vertex counts too where no surface found under the
  // cursor hides it, the body's own faces included (hiddenFromEye() with
  // `ownHides`): at a slot's inner corner seen from above the sheet, the
  // thickness edge between the slot's walls came after the sheet's back
  // face edge that ends at the same corner, nearer the eye, while its own
  // walls are edge-on or behind; an edge on the body's far side that meets
  // the first edge at an outline's corner stays behind it, hidden.
  void nearestEdgeOfFaceFirst() const {
    const int first = myIndexes.Lower();
    const int edgeIndex = myIndexes(first);
    const occ::handle<SelectMgr_EntityOwner>& edgeOwner = mystored.FindKey(edgeIndex);
    const TopoDS_Shape* edge = ownedShape(edgeOwner);
    if (edge == nullptr || edge->ShapeType() != TopAbs_EDGE) {
      return;
    }
    const SelectMgr_SortCriterion& edgeHit = mystored.FindFromIndex(edgeIndex);
    const SelectMgr_SelectableObject* edgeSource = source(edgeOwner);
    const TopoDS_Shape* face = nullptr;
    const SelectMgr_SortCriterion* faceHit = nullptr;
    for (int rank = first + 1; rank <= myIndexes.Upper() && face == nullptr; ++rank) {
      const int index = myIndexes(rank);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      if (shape == nullptr || shape->ShapeType() != TopAbs_FACE || source(owner) != edgeSource ||
          hit.ZLayerPosition != edgeHit.ZLayerPosition) {
        continue;
      }
      if (bounds(*edge, *shape) && onSurface(edgeHit, hit) && !edgeOn(hit)) {
        face = shape;
        faceHit = &hit;
      } else {
        break; // the face in front is not the first edge's
      }
    }
    const auto meetsFirst = [edge](const TopoDS_Shape& other) {
      for (TopExp_Explorer explorer(other, TopAbs_VERTEX); explorer.More(); explorer.Next()) {
        if (bounds(explorer.Current(), *edge)) {
          return true;
        }
      }
      return false;
    };
    const double edgeOffset = cursorOffset(edgeHit);
    int bestRank = -1;
    double bestOffset = edgeOffset;
    for (int rank = first + 1; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      if (shape == nullptr || shape->ShapeType() != TopAbs_EDGE || shape->IsSame(*edge) ||
          source(owner) != edgeSource || hit.ZLayerPosition != edgeHit.ZLayerPosition ||
          (m_last && goesLast(owner))) {
        continue;
      }
      const double offset = cursorOffset(hit);
      if (offset >= bestOffset) {
        continue;
      }
      const bool ofFace = face != nullptr && onSurface(hit, *faceHit) && bounds(*shape, *face);
      if (!ofFace && (!meetsFirst(*shape) || hiddenFromEye(hit.Point, edgeSource, true))) {
        continue;
      }
      bestOffset = offset;
      bestRank = rank;
    }
    if (bestRank < 0) {
      return;
    }
    const int bestIndex = myIndexes(bestRank);
    for (int rank = bestRank; rank > first; --rank) {
      myIndexes(rank) = myIndexes(rank - 1);
    }
    myIndexes(first) = bestIndex;
  }

  void edgesFirst() const {
    const int first = myIndexes.Lower();
    const int nearestIndex = myIndexes(first);
    const occ::handle<SelectMgr_EntityOwner>& nearest = mystored.FindKey(nearestIndex);
    const TopoDS_Shape* nearestShape = ownedShape(nearest);
    const int nearestDimension = nearestShape != nullptr ? dimensionOf(*nearestShape) : -1;
    const auto* nearestSource = source(nearest);
    if (nearestDimension < 1) {
      return; // not a body's face or edge
    }
    const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(nearestIndex);
    struct Candidate {
      int index;     // into mystored
      int dimension; // vertices before edges
      double offset; // from the cursor, in the entity's pick widths
      TopoDS_Shape shape;
      gp_Vec way; // from the cursor, across the line of sight (wayTo())
    };
    std::vector<Candidate> promoted;
    std::vector<int> rest;
    for (int rank = first + 1; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const int dimension = shape != nullptr ? dimensionOf(*shape) : -1;
      const SelectMgr_SortCriterion& data = mystored.FindFromIndex(index);
      if (dimension < 0 || dimension >= nearestDimension || source(owner) != nearestSource ||
          !onSurface(data, hit) || !bounds(*shape, *nearestShape)) {
        rest.push_back(index);
        continue;
      }
      // The same edge may be hit through both its overlay and the body.
      // Count it once, including for the narrow-face rule below.
      if (std::any_of(promoted.begin(), promoted.end(), [&](const Candidate& other) {
            return shape->IsSame(other.shape);
          })) {
        rest.push_back(index);
        continue;
      }
      promoted.push_back({index, dimension, cursorOffset(data),
                          *shape, wayTo(data)});
    }
    std::stable_sort(promoted.begin(), promoted.end(), [](const Candidate& a, const Candidate& b) {
      return a.dimension != b.dimension ? a.dimension < b.dimension : a.offset < b.offset;
    });
    // A face narrower on screen than two edges' pick widths (a fillet's
    // strip) has an edge in reach on each side: the edges come first only
    // where the cursor is clearly nearer one of them, so that the strip's
    // middle still picks the face. An edge meeting the nearest one at a
    // corner is not on the other side (betweenOpposites(), mitcad#5463): a
    // thin sheet's short thickness edge comes before its side face.
    const auto edges = std::find_if(promoted.begin(), promoted.end(),
                                    [](const Candidate& candidate) { return candidate.dimension == 1; });
    std::vector<EdgeReach> reach;
    for (auto edge = edges; edge != promoted.end(); ++edge) {
      reach.push_back({edge->shape, edge->offset, edge->way});
    }
    if (nearestDimension == 2 && betweenOpposites(reach)) {
      promoted.erase(edges, promoted.end());
      rest.clear();
      for (int rank = first + 1; rank <= myIndexes.Upper(); ++rank) {
        const int index = myIndexes(rank);
        if (std::none_of(promoted.begin(), promoted.end(),
                         [index](const Candidate& candidate) { return candidate.index == index; })) {
          rest.push_back(index);
        }
      }
    }
    if (promoted.empty()) {
      return;
    }
    int rank = first;
    for (const Candidate& candidate : promoted) {
      myIndexes(rank++) = candidate.index;
    }
    myIndexes(rank++) = nearestIndex;
    for (const int index : rest) {
      myIndexes(rank++) = index;
    }
  }

  // The bodies' edges and vertices behind a see-through face before it
  // (setPickThrough, mitcad#7397). Where that face is still first after the
  // rules above, the edges and vertices of any body found under the cursor
  // within their pick widths come before it, vertices first, each kind by its
  // distance from the cursor, as edgesFirst() ranks the face's own. One that
  // a face drawn opaque hides (a preview's, setPickOccluders) stays where it
  // is. The face's own edges in reach here are the two sides of a strip that
  // edgesFirst() left behind it, the cursor between them: there only an edge
  // or vertex clearly nearer the cursor than both comes first, so that a
  // narrow face's middle still picks it over the edges of its far side,
  // which lie beside its own on screen.
  void behindSeeThroughFirst() const {
    if (!m_through || !m_parts) {
      return;
    }
    const int first = myIndexes.Lower();
    const int nearestIndex = myIndexes(first);
    const occ::handle<SelectMgr_EntityOwner>& nearest = mystored.FindKey(nearestIndex);
    const TopoDS_Shape* face = ownedShape(nearest);
    if (face == nullptr || dimensionOf(*face) != 2 || !m_through(nearest)) {
      return;
    }
    const SelectMgr_SortCriterion& faceHit = mystored.FindFromIndex(nearestIndex);
    const SelectMgr_SelectableObject* faceSource = source(nearest);
    struct Candidate {
      int index;     // into mystored
      int dimension; // vertices before edges
      double offset; // from the cursor, in the entity's pick widths
      TopoDS_Shape shape;
      const SelectMgr_SelectableObject* source; // copies of a body share its shapes
    };
    std::vector<Candidate> behind;
    double ownEdge = std::numeric_limits<double>::infinity();
    for (int rank = first + 1; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const int dimension = shape != nullptr ? dimensionOf(*shape) : -1;
      if (dimension < 0 || dimension > 1 || !bodyPart(owner)) {
        continue;
      }
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      const SelectMgr_SelectableObject* from = source(owner);
      const double offset = cursorOffset(hit);
      if (from == faceSource && onSurface(hit, faceHit) && bounds(*shape, *face)) {
        ownEdge = std::min(ownEdge, offset);
        continue;
      }
      // Hit through both its overlay and the body: once, as in edgesFirst().
      if (std::any_of(behind.begin(), behind.end(), [&](const Candidate& other) {
            return other.source == from && shape->IsSame(other.shape);
          })) {
        continue;
      }
      if (!hiddenFromEye(hit.Point, from, true)) {
        behind.push_back({index, dimension, offset, *shape, from});
      }
    }
    behind.erase(std::remove_if(behind.begin(), behind.end(),
                                [ownEdge](const Candidate& candidate) {
                                  return candidate.offset > kNearerEdge * ownEdge;
                                }),
                 behind.end());
    if (behind.empty()) {
      return;
    }
    std::stable_sort(behind.begin(), behind.end(), [](const Candidate& a, const Candidate& b) {
      return a.dimension != b.dimension ? a.dimension < b.dimension : a.offset < b.offset;
    });
    std::vector<int> order;
    for (const Candidate& candidate : behind) {
      order.push_back(candidate.index);
    }
    for (int rank = first; rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      if (std::none_of(behind.begin(), behind.end(),
                       [index](const Candidate& candidate) { return candidate.index == index; })) {
        order.push_back(index);
      }
    }
    int rank = first;
    for (const int index : order) {
      myIndexes(rank++) = index;
    }
  }

  // Whether the owner is a body's (setPickThrough's `parts`), asked once for
  // each object in a pick, as the answers above.
  bool bodyPart(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_foundParts.of(owner->Selectable().get(), [this, &owner] { return m_parts(owner); });
  }

  // An edge or vertex of a transparent body found under the cursor
  // (transparentPartsFirst).
  struct TransparentPart {
    int index;     // into mystored
    int dimension; // 0 for a vertex, 1 for an edge
    double offset; // from the cursor, in the entity's pick widths
    double depth;
    TopoDS_Shape shape;
    const SelectMgr_SelectableObject* source; // copies of a body share its shapes
  };

  // Whether the part goes before an edge or vertex: a vertex before an edge,
  // else the one nearer the cursor, and of two at one place on screen the one
  // nearer the eye. Not at the same depth too: a part on another body's own
  // edge leaves that edge where it is.
  static bool goesBefore(const TransparentPart& part, const int dimension, const double offset, const double depth) {
    if (part.dimension != dimension) {
      return part.dimension < dimension;
    }
    if (std::abs(part.offset - offset) > kSameOffset) {
      return part.offset < offset;
    }
    return part.depth < depth - kHiddenDepth;
  }

  // The edges and vertices of the transparent bodies (setPickTransparent,
  // mitcad#7452) before the faces under the cursor, their own bodies' and
  // those of the bodies they are seen over. lastBehind() put them behind
  // everything with their faces, which stay there, so that a click away from
  // them goes through the body as before (mitcad#1093). The order among them
  // and with the other bodies' edges and vertices is goesBefore()'s. One that
  // a face drawn opaque hides stays where it is. Sketch curves, axes and
  // handles in front keep their place, but for the curves an input puts
  // behind the bodies (setPickYield); a plane or a sketch region is passed
  // where it lies behind. The middle of a transparent body's own narrow face
  // is picked as in behindSeeThroughFirst().
  void transparentPartsFirst() const {
    if (!m_transparent || !m_parts) {
      return;
    }
    std::vector<int> order;
    std::vector<TransparentPart> parts;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      order.push_back(index);
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const int dimension = shape != nullptr ? dimensionOf(*shape) : -1;
      if (dimension < 0 || dimension > 1 || !ofTransparent(owner)) {
        continue;
      }
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      const SelectMgr_SelectableObject* from = source(owner);
      // Hit through both its overlay and the body: once, as in edgesFirst().
      if (std::any_of(parts.begin(), parts.end(), [&](const TransparentPart& other) {
            return other.source == from && shape->IsSame(other.shape);
          })) {
        continue;
      }
      if (!hiddenFromEye(hit.Point, from, true)) {
        parts.push_back({index, dimension, cursorOffset(hit), hit.Depth, *shape, from});
      }
    }
    if (parts.empty()) {
      return;
    }
    const double reach = kNearerEdge * besideNarrowFace(order);
    parts.erase(std::remove_if(parts.begin(), parts.end(),
                               [reach](const TransparentPart& part) { return part.offset > reach; }),
                parts.end());
    for (const TransparentPart& part : parts) {
      m_transparentRanked.insert(part.index);
    }
    order.erase(std::remove_if(order.begin(), order.end(),
                               [this](const int index) { return m_transparentRanked.count(index) != 0; }),
                order.end());
    // The first of the parts left at a time, before the first item it goes
    // ahead of and after the part placed before it.
    std::size_t at = 0;
    while (!parts.empty()) {
      auto next = parts.begin();
      for (auto part = std::next(next); part != parts.end(); ++part) {
        if (goesBefore(*part, next->dimension, next->offset, next->depth)) {
          next = part;
        }
      }
      while (at < order.size() && !passes(*next, order[at])) {
        ++at;
      }
      order.insert(order.begin() + static_cast<std::ptrdiff_t>(at), next->index);
      ++at;
      parts.erase(next);
    }
    int rank = myIndexes.Lower();
    for (const int index : order) {
      myIndexes(rank++) = index;
    }
  }

  // Whether a transparent body's edge or vertex goes ahead of the item.
  bool passes(const TransparentPart& part, const int index) const {
    const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
    const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
    if (bodyPart(owner)) {
      const TopoDS_Shape* shape = ownedShape(owner);
      const int dimension = shape != nullptr ? dimensionOf(*shape) : -1;
      // A face, or a whole body where an input takes bodies.
      return dimension < 0 || dimension > 1 || goesBefore(part, dimension, cursorOffset(hit), hit.Depth);
    }
    if (m_yields && m_over && m_yields(owner) && m_over(mystored.FindKey(part.index))) {
      return true;
    }
    return m_areas && m_foundAreas.of(owner->Selectable().get(), [this, &owner] { return m_areas(owner); }) &&
           part.depth - hit.Depth <= mystored.FindFromIndex(part.index).Tolerance + hit.Tolerance;
  }

  // Where the first face in the order is a transparent body's own, narrow
  // here, the cursor between two opposite edges of it (betweenOpposites(), as
  // in edgesFirst()): the offset of the nearer one. Else infinite.
  double besideNarrowFace(const std::vector<int>& order) const {
    constexpr double kNone = std::numeric_limits<double>::infinity();
    const auto first = std::find_if(order.begin(), order.end(), [this](const int index) {
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      return shape != nullptr && dimensionOf(*shape) == 2 && bodyPart(owner);
    });
    if (first == order.end() || !ofTransparent(mystored.FindKey(*first))) {
      return kNone;
    }
    const TopoDS_Shape& face = *ownedShape(mystored.FindKey(*first));
    const SelectMgr_SortCriterion& faceHit = mystored.FindFromIndex(*first);
    const SelectMgr_SelectableObject* faceSource = source(mystored.FindKey(*first));
    std::vector<EdgeReach> edges;
    for (const int index : order) {
      const occ::handle<SelectMgr_EntityOwner>& owner = mystored.FindKey(index);
      const TopoDS_Shape* shape = ownedShape(owner);
      const SelectMgr_SortCriterion& hit = mystored.FindFromIndex(index);
      if (shape == nullptr || dimensionOf(*shape) != 1 || source(owner) != faceSource || !onSurface(hit, faceHit) ||
          !bounds(*shape, face) || std::any_of(edges.begin(), edges.end(), [shape](const EdgeReach& edge) {
            return edge.shape.IsSame(*shape);
          })) {
        continue;
      }
      edges.push_back({*shape, cursorOffset(hit), wayTo(hit)});
    }
    std::sort(edges.begin(), edges.end(), [](const EdgeReach& a, const EdgeReach& b) { return a.offset < b.offset; });
    return betweenOpposites(edges) ? edges.front().offset : kNone;
  }

  // Whether the owner is a transparent body's (setPickTransparent), asked
  // once for each object in a pick.
  bool ofTransparent(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_foundTransparent.of(owner->Selectable().get(), [this, &owner] { return m_transparent(owner); });
  }

  PickSourceResolver m_sources;
  PickCoverResolver m_covers;
  // Their answers in this pick (source(), coveredFirst()).
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, const SelectMgr_SelectableObject*> m_foundSources;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, const SelectMgr_SelectableObject*> m_foundCovers;
  PickNamer m_namer;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_preferred;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_last;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_yields;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_over;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_ahead;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_passed;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_first;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_firstPassed;
  mutable bool m_prioritized = false;
  mutable bool m_movedAhead = false;
  mutable bool m_movedFirst = false;
  // setPickOccluders(), and what one pick found of them (occluders(),
  // hiddenHit()).
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_hides;
  mutable bool m_occludersFound = false;
  mutable std::vector<Occluders> m_occluders;
  mutable std::map<int, bool> m_hiddenHits;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundHides;
  // setPickThrough(), and which objects of one pick are bodies (bodyPart()).
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_through;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_parts;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundParts;
  // setPickTransparent(), what one pick found of them, and the edges and
  // vertices it ranked (indexes into mystored).
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_transparent;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_areas;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_transparentPreferred;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundTransparent;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundAreas;
  mutable std::unordered_set<int> m_transparentRanked;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundPreferred;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundLast;
  // setPickAxes(), and which objects of one pick are axes.
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_axes;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_own;
  std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)> m_planes;
  mutable mitcad::PickAnswers<SelectMgr_SelectableObject, bool> m_foundAxes;
  // meshOf()'s boxes and treeOf()'s trees, kept between picks up to
  // kTreeTriangles triangles (a map: m_occluders points into it).
  mutable std::map<const Poly_Triangulation*, SightMesh> m_meshes;
  mutable long long m_meshTriangles = 0;
  // depthOnRay()'s: each object's entities by owner, and its square around
  // the cursor, for one pick.
  mutable mitcad::PickOwnParts<SelectMgr_SelectableObject, SelectMgr_EntityOwner> m_ownParts;
  mutable std::unordered_map<const SelectMgr_SelectableObject*, std::optional<SelectMgr_SelectingVolumeManager>>
      m_narrowed;
  // The rules' time since the start (pickWork()).
  mutable long long m_orderingNs = 0;
  // queueTrees()'s, those from m_treeNext on still to be built.
  std::vector<occ::handle<Select3D_SensitiveSet>> m_treeQueue;
  std::size_t m_treeNext = 0;

  // Whether an edge or vertex picked with a face lies on the face's surface
  // where the face was hit (within both pick widths), not behind it: the
  // distance from the tangent plane there. Without the face's normal, the
  // depths are compared instead.
  static bool onSurface(const SelectMgr_SortCriterion& part, const SelectMgr_SortCriterion& face) {
    const double tolerance = part.Tolerance + face.Tolerance;
    if (face.Normal.Modulus() <= 0.0f) {
      return part.Depth - face.Depth <= tolerance;
    }
    const gp_Vec normal(face.Normal.x(), face.Normal.y(), face.Normal.z());
    return std::abs(gp_Vec(face.Point, part.Point).Dot(normal)) <= tolerance;
  }
};

// The search trees of the faces and edges OCCT picks are built as before, by
// its own builder, and timed (PickTreeClock, mitcad#5877). OCCT has one
// builder for all of them: set once, with the first view, before anything is
// displayed.
void timeSearchTrees() {
  static const bool set = [] {
    Select3D_SensitiveSet::SetDefaultBVHBuilder(new TimedTreeBuilder(Select3D_SensitiveSet::DefaultBVHBuilder()));
    return true;
  }();
  (void)set;
}

class PickContext : public AIS_InteractiveContext {
  DEFINE_STANDARD_RTTI_INLINE(PickContext, AIS_InteractiveContext)

public:
  explicit PickContext(const occ::handle<V3d_Viewer>& viewer) : AIS_InteractiveContext(viewer) {
    setViewTessellation(DefaultDrawer());
    // Nothing is displayed yet: the selection manager can still change.
    mgrSelector = new SelectMgr_SelectionManager(new EdgeFirstSelector());
    timeSearchTrees();
  }

  // Room for `more` objects to come (reserveDisplayed, mitcad#6489).
  void reserveObjects(std::size_t more) {
    myObjects.ReSize(static_cast<std::size_t>(myObjects.Extent()) + more);
  }
};

} // namespace

occ::handle<AIS_InteractiveContext> makePickContext(const occ::handle<V3d_Viewer>& viewer) {
  return new PickContext(viewer);
}

void setPickSources(const occ::handle<AIS_InteractiveContext>& context, PickSourceResolver resolve) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) { selector->setSources(std::move(resolve)); }
}

PickCost pickCost(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return selector.IsNull() ? PickCost() : selector->cost();
}

PickWork pickWork(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return selector.IsNull() ? PickWork() : selector->work();
}

void reserveDisplayed(const occ::handle<AIS_InteractiveContext>& context, std::size_t more) {
  if (const auto own = occ::handle<PickContext>::DownCast(context); !own.IsNull()) {
    own->reserveObjects(more);
  }
  if (const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector()); !selector.IsNull()) {
    selector->reserveObjects(more);
  }
}

void queuePickTrees(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->queueTrees();
  }
}

bool buildPickTrees(const occ::handle<AIS_InteractiveContext>& context, int milliseconds) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return !selector.IsNull() && selector->buildTrees(milliseconds);
}

void setPickCovers(const occ::handle<AIS_InteractiveContext>& context, PickCoverResolver resolve) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setCovers(std::move(resolve));
  }
}

void setPickNamer(const occ::handle<AIS_InteractiveContext>& context, PickNamer name) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setNamer(std::move(name));
  }
}

void setPickPriority(const occ::handle<AIS_InteractiveContext>& context, PickPreference preferred) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setPreferred(std::move(preferred));
  }
}

void setPickLast(const occ::handle<AIS_InteractiveContext>& context, PickPreference last) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setLast(std::move(last));
  }
}

void setPickYield(const occ::handle<AIS_InteractiveContext>& context, PickPreference yields,
                  PickPreference over) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setYield(std::move(yields), std::move(over));
  }
}

bool pickPrioritized(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return !selector.IsNull() && selector->prioritized();
}

void setPickAhead(const occ::handle<AIS_InteractiveContext>& context, PickPreference ahead,
                  PickPreference passed) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setAhead(std::move(ahead), std::move(passed));
  }
}

bool pickMovedAhead(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return !selector.IsNull() && selector->movedAhead();
}

void setPickSketchFirst(const occ::handle<AIS_InteractiveContext>& context, PickPreference first,
                        PickPreference passed) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setSketchFirst(std::move(first), std::move(passed));
  }
}

bool pickSketchFirst(const occ::handle<AIS_InteractiveContext>& context) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  return !selector.IsNull() && selector->movedFirst();
}

void setPickOccluders(const occ::handle<AIS_InteractiveContext>& context, PickPreference hides) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setOccluders(std::move(hides));
  }
}

void setPickThrough(const occ::handle<AIS_InteractiveContext>& context, PickPreference through,
                    PickPreference parts) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setThrough(std::move(through), std::move(parts));
  }
}

void setPickTransparent(const occ::handle<AIS_InteractiveContext>& context, PickPreference transparent,
                        PickPreference areas, PickPreference preferred) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setTransparent(std::move(transparent), std::move(areas), std::move(preferred));
  }
}

void setPickAxes(const occ::handle<AIS_InteractiveContext>& context, PickPreference axes, PickPreference own,
                 PickPreference planes) {
  const auto selector = occ::handle<EdgeFirstSelector>::DownCast(context->MainSelector());
  if (!selector.IsNull()) {
    selector->setAxes(std::move(axes), std::move(own), std::move(planes));
  }
}

} // namespace mitcad
