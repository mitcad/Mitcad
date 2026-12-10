// SPDX-License-Identifier: MIT
#include "PickContext.hpp"
#include "view/ViewTessellation.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <string>
#include <functional>
#include <iterator>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <QDebug>
#include <QString>
#include <QtGlobal>

#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <Select3D_SensitiveEntity.hxx>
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
#include <TopExp_Explorer.hxx>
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
  void SortResult() const override {
    StdSelect_ViewerSelector3d::SortResult();
    m_prioritized = false;
    m_movedAhead = false;
    m_movedFirst = false;
    // Only a click or the hover has one item to choose; a window takes all.
    // (With nothing picked, the indexes are left over from the last pick.)
    if (mystored.Extent() < 2 ||
        mySelectingVolumeMgr.GetActiveSelectionType() != SelectMgr_SelectionType_Point) {
      return;
    }
    facesBeforeTheirBody();
    nearestOnRayFirst();
    coveredFirst();
    yieldingBehind();
    narrowFaceFirst();
    lastBehind();
    edgesFirst();
    aheadOfAreas();
    editedSketchFirst();
    preferredFirst();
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

private:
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
    // The object's square, made once: a body's faces have no location of
    // their own.
    std::optional<SelectMgr_SelectingVolumeManager> objectNarrow;
    double depth = std::numeric_limits<double>::infinity();
    for (int i = 0; i < (*set)->Size(); ++i) {
      const occ::handle<SelectMgr_SensitiveEntity>& entity = (*set)->GetSensitiveById(i);
      if (entity.IsNull() || !entity->IsActiveForSelection()) {
        continue;
      }
      const occ::handle<Select3D_SensitiveEntity>& sensitive = entity->BaseSensitive();
      if (sensitive.IsNull() || sensitive->OwnerId() != owner) {
        continue;
      }
      if (!sensitive->TransformPersistence().IsNull()) {
        return std::nullopt;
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
    }
    return depth;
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
      (m_last(mystored.FindKey(index)) ? behind : front).push_back(index);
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
      const SelectMgr_SelectableObject* covered = m_covers(mystored.FindKey(order[i]));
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
  // nearer other one.
  void preferredFirst() const {
    if (!m_preferred) {
      return;
    }
    std::vector<int> preferred;
    std::vector<int> others;
    for (int rank = myIndexes.Lower(); rank <= myIndexes.Upper(); ++rank) {
      const int index = myIndexes(rank);
      (m_preferred(mystored.FindKey(index)) ? preferred : others).push_back(index);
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

  const SelectMgr_SelectableObject* source(const occ::handle<SelectMgr_EntityOwner>& owner) const {
    return m_sources ? m_sources(owner) : owner->Selectable().get();
  }

  double cursorOffset(const SelectMgr_SortCriterion& hit) const {
    const gp_Vec toHit(mySelectingVolumeMgr.GetNearPickedPnt(), hit.Point);
    const double distance = toHit.Crossed(gp_Vec(mySelectingVolumeMgr.GetViewRayDirection())).Magnitude();
    return hit.Tolerance > 0.0 ? distance / hit.Tolerance : distance;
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
          (nearestEdge && (!bounds(*nearestShape, *face) || !onSurface(edgeHit, faceHit)))) { continue; }
      std::vector<std::pair<TopoDS_Shape, double>> edges;
      bool sharesBoundary = nearestEdge;
      for (int rank = first; rank <= myIndexes.Upper(); ++rank) {
        const int index = myIndexes(rank);
        const auto& owner = mystored.FindKey(index);
        const TopoDS_Shape* shape = ownedShape(owner);
        const auto& hit = mystored.FindFromIndex(index);
        if (!shape || shape->ShapeType() != TopAbs_EDGE || source(owner) != nearestSource ||
            !bounds(*shape, *face) || !onSurface(hit, faceHit) ||
            std::any_of(edges.begin(), edges.end(), [&](const auto& edge) { return edge.first.IsSame(*shape); })) {
          continue;
        }
        sharesBoundary = sharesBoundary || bounds(*shape, *nearestShape);
        edges.emplace_back(*shape, cursorOffset(hit));
      }
      std::sort(edges.begin(), edges.end(), [](const auto& a, const auto& b) { return a.second < b.second; });
      if (!sharesBoundary || edges.size() < 2 || edges[0].second <= kNearerEdge * edges[1].second) { continue; }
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
          !bounds(*shape, *nearestShape) || !onSurface(data, hit)) {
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
                          *shape});
    }
    std::stable_sort(promoted.begin(), promoted.end(), [](const Candidate& a, const Candidate& b) {
      return a.dimension != b.dimension ? a.dimension < b.dimension : a.offset < b.offset;
    });
    // A face narrower on screen than two edges' pick widths (a fillet's
    // strip) has an edge in reach on each side: the edges come first only
    // where the cursor is clearly nearer one of them, so that the strip's
    // middle still picks the face.
    const auto edges = std::find_if(promoted.begin(), promoted.end(),
                                    [](const Candidate& candidate) { return candidate.dimension == 1; });
    if (nearestDimension == 2 && std::distance(edges, promoted.end()) >= 2 &&
        edges->offset > kNearerEdge * std::next(edges)->offset) {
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

  PickSourceResolver m_sources;
  PickCoverResolver m_covers;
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

class PickContext : public AIS_InteractiveContext {
  DEFINE_STANDARD_RTTI_INLINE(PickContext, AIS_InteractiveContext)

public:
  explicit PickContext(const occ::handle<V3d_Viewer>& viewer) : AIS_InteractiveContext(viewer) {
    setViewTessellation(DefaultDrawer());
    // Nothing is displayed yet: the selection manager can still change.
    mgrSelector = new SelectMgr_SelectionManager(new EdgeFirstSelector());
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

} // namespace mitcad
