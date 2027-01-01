// SPDX-License-Identifier: MIT
// CommandSession: the hover of a tangent chain (mitcad#290). With Tangent
// Chain on, Fillet, Chamfer and the face tools take the whole chain of a
// picked edge or face; the hover shows it before the click. And the point
// under the mouse for a command that previews a click there (mitcad#417),
// and the point of a chosen plane under the mouse anywhere in the view
// (mitcad#1196), and a left drag the command takes on a plane of its own
// with the lines it draws over the view meanwhile (mitcad#3997), and a drag
// over the items under the pointer (mitcad#4145), which may pick more kinds
// than the active input while it is held (mitcad#4413). The rest of the
// session is in CommandSession.cpp.
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QScopeGuard>
#include <QtLogging>

#include <BRep_Builder.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>

#include "../mcp/LogNames.hpp"
#include "CommandSession.hpp"
#include "Json.hpp"
#include "ManipulatorOverlay.hpp"

namespace mitcad {
namespace {

// A query for the chains of a body slower than this is logged as slow; its
// answer is still used (the next hovers over the body only look it up).
constexpr qint64 kSlowChainsMs = 1000;

// The pointer has rested this long after a light preview: the feature's
// own preview is computed (CommandDef::lightPreview, mitcad#1713).
constexpr int kPointerRestMs = 350;
// The pointer has rested this long: the light preview of a command whose
// light preview is of the pointer alone, while it is not live
// (CommandDef::lightPreviewLive).
constexpr int kLightRestMs = 300;
// A live one that finds the model taken, or calls that wait for it, asks
// again this soon.
constexpr int kLightAgainMs = 15;

} // namespace

void CommandSession::hovered(const SelectionItem& item) {
  if (m_done) {
    return;
  }
  m_hovered = item;
  // The chain and the command's own markers read the model: a hover queued
  // as a job began waits for it, the last one only (mitcad#6114).
  const bool held = m_host.modelHeld();
  if (held && !m_hoverWaits) {
    m_hoverWaits = true;
    m_host.whenIdle(this, [this] {
      m_hoverWaits = false;
      hovered(m_hovered);
    });
  }
  if (!held || !item.isValid()) {
    updateHoverChain(); // off the bodies it only takes the chain away
  }
  // Another item under the pointer, or none: the provisional marker of the
  // one before goes; the next move over this one asks for its own
  // (hoverMoved, with where the pointer is on it).
  if (m_hoverMarker && item != m_hoverMarkerItem) {
    clearHoverMarker();
  }
  // What the command shows for the hover (mitcad#375: BUILD's junctions
  // of the profile under the mouse): its markers again.
  if (!held && m_def.hover && m_def.hover(item, m_state, m_host)) {
    updateManipulators();
  }
  // Off the bodies: no point under the mouse for hoverPreview.
  if (!item.isValid()) {
    hoverMoved(item);
  }
}

void CommandSession::hoverMoved(const SelectionItem& item) {
  updateHoverMarker(item);
  // What is there may depend on where on it the pointer is (mitcad#7845: an
  // end's treatment near that end).
  if (const InputDef* input = activeInput(); !m_done && input != nullptr && input->wholeThings && item.isValid()) {
    m_hovered = item;
    showWholeThing(*input, item);
  }
  // A live light preview ends where the pointer stopped: the last item
  // under it once the model is idle, as pointerMoved does (mitcad#1952: the
  // route under way is of a place the pointer has left).
  if (!m_done && !m_commitRequested && m_def.hoverPreview && m_def.lightPreviewLive && m_host.modelBusy()) {
    m_hoverLater = item;
    if (!m_hoverLaterWaits) {
      m_hoverLaterWaits = true;
      m_host.whenIdle(this, [this] {
        m_hoverLaterWaits = false;
        if (m_done) {
          return;
        }
        hoverMoved(m_hoverLater);
        // The view picks nothing while a job runs and forgets what it had
        // detected as one starts, so no item here may only mean that: the
        // view picks again where the pointer rests, which sends no move
        // (mitcad#6235: no route to the item under it).
        if (!m_hoverLater.isValid() && !m_commitRequested && m_pointer) {
          m_host.viewer().pickHoverAgain(*m_pointer);
        }
      });
    }
    return;
  }
  // A move while the model computes or the view turns is left out: the
  // next one comes soon enough.
  // Nor once OK waits for the model (resumePendingCommit): the item ends
  // where it was confirmed, not where the pointer went after.
  if (m_done || m_commitRequested || !m_def.hoverPreview || m_host.modelBusy() || m_host.viewer().isNavigating()) {
    return;
  }
  if (m_def.hoverPreview(item, m_state, m_host)) {
    pointerPreview();
  }
}

void CommandSession::updateHoverMarker(const SelectionItem& item) {
  if (m_done || !m_def.hoverMarker) {
    return;
  }
  const InputDef* input = activeInput();
  // Only over an item a click would give the active input: none off the
  // items, out of the view, on a refused one, after OK.
  const bool over = input != nullptr && input->type == InputDef::Type::Selection && item.isValid() &&
                    !m_commitRequested;
  if (over && (m_host.modelBusy() || m_host.viewer().isNavigating())) {
    return; // the next move asks again (the input and the command may query the model)
  }
  if (!over) {
    m_hoverAskedItem = SelectionItem();
    m_hoverAskedInput.clear();
  } else if (m_def.hoverMarkerByItem) {
    // A marker of the item alone (mitcad#4350): one question per item the
    // pointer comes onto, none at the moves over it. A click that picked
    // it cleared its marker (picked), which stays gone while the pointer
    // stays on it.
    if (item == m_hoverAskedItem && m_active == m_hoverAskedInput) {
      return;
    }
    m_hoverAskedItem = item;
    m_hoverAskedInput = m_active;
  }
  std::optional<PreviewMarker> marker;
  if (over && acceptsNow(input, item) && referable(item).has_value()) {
    try {
      marker = m_def.hoverMarker(m_active, item, m_state, m_host);
    } catch (const std::exception&) {
      marker.reset(); // the model could not tell: no marker
    }
    if (marker) {
      marker->input = m_active;
      marker->provisional = true;
    }
  }
  if (!marker && !m_hoverMarker) {
    return;
  }
  if (marker && m_hoverMarker && marker->input == m_hoverMarker->input && marker->label == m_hoverMarker->label &&
      marker->refused == m_hoverMarker->refused && marker->point.IsEqual(m_hoverMarker->point, 1e-9) &&
      item == m_hoverMarkerItem) {
    return; // the same end: nothing to draw again
  }
  m_hoverMarker = marker;
  m_hoverMarkerItem = marker ? item : SelectionItem();
  updateManipulators();
}

void CommandSession::clearHoverMarker() {
  if (!m_hoverMarker) {
    return;
  }
  m_hoverMarker.reset();
  m_hoverMarkerItem = SelectionItem();
  updateManipulators();
}

void CommandSession::pointerMoved(std::optional<QPointF> position) {
  if (m_done || !m_def.cursorPlane || !m_def.cursorPlaneMoved) {
    return;
  }
  m_pointer = position;
  m_hoverAskedAtRest = false;
  if (m_host.viewer().isNavigating() || m_commitRequested) {
    return; // the next move comes soon enough; after OK, none is wanted
  }
  if (m_host.modelBusy()) {
    // The last place of the mouse once the model is idle: the preview ends
    // where the mouse stopped.
    if (!m_pointerWaits) {
      m_pointerWaits = true;
      m_host.whenIdle(this, [this] {
        m_pointerWaits = false;
        if (!m_done) {
          pointerMoved(m_pointer);
        }
      });
    }
    return;
  }
  const std::optional<gp_Ax3> plane = m_def.cursorPlane(m_state);
  if (!plane) {
    return;
  }
  const std::optional<gp_Pnt> point = position ? m_host.viewer().planePoint(*position, *plane) : std::nullopt;
  if (m_def.cursorPlaneMoved(point, m_state, m_host)) {
    pointerPreview();
  }
  updateViewZones(); // what the command draws under the pointer (mitcad#3997)
}

void CommandSession::updateViewZones() {
  if (!m_manipulators || !m_def.viewZones) {
    return;
  }
  std::vector<ViewZone> zones;
  if (!m_done) {
    try {
      zones = m_def.viewZones(m_state, m_host);
    } catch (const std::exception&) {
      zones.clear();
    }
  }
  m_manipulators->setZones(std::move(zones));
}

// A left drag on a plane of the command's own (CommandDef::dragPlane,
// mitcad#3997): the view holds a left press the command takes, and passes
// its moves and its release here instead of selecting.
void CommandSession::hookPlaneDrag() {
  if ((!m_def.dragPlane || !m_def.planeDragged) && !m_def.itemDragged) {
    return;
  }
  OcctViewer& viewer = m_host.viewer();
  m_planeDragViewer = &viewer;
  PlaneDrag drag;
  drag.pressed = [this](const QPointF& position) { return planeDragPressed(position); };
  drag.moved = [this](const QPointF& position) { planeDragMoved(position); };
  drag.finished = [this](const QPointF& position) { planeDragReleased(position); };
  drag.cancelled = [this] { planeDragCancelled(); };
  viewer.setPlaneDrag(this, std::move(drag));
}

bool CommandSession::planeDragPressed(const QPointF& position) {
  m_planeDragFrom.reset();
  m_planeDragPlane.reset();
  m_itemDragHeld = false;
  if (m_done || m_suspended || m_cancelRequested || m_committing || m_commitRequested ||
      (m_presenter && !m_presenter->inputEnabled(m_active))) {
    return false;
  }
  if (m_def.itemDragged && !m_def.dragPlane) {
    return itemDragPressed(position);
  }
  const std::optional<gp_Ax3> plane = m_def.dragPlane(m_state);
  if (!plane) {
    return false;
  }
  const std::optional<gp_Pnt> from = m_host.viewer().planePoint(position, *plane);
  if (!from || !m_def.planeDragged(*from, *from, PlaneDragPhase::Pressed, m_state, m_host)) {
    return false;
  }
  m_planeDragPlane = plane;
  m_planeDragFrom = from;
  return true;
}

void CommandSession::planeDragMoved(const QPointF& position) {
  if (m_itemDragHeld) {
    itemDragMoved(position);
    return;
  }
  if (m_done || !m_planeDragFrom || !m_planeDragPlane) {
    return;
  }
  // The drag's own lines only: no model question, also while it computes.
  const std::optional<gp_Pnt> to = m_host.viewer().planePoint(position, *m_planeDragPlane);
  if (to && m_def.planeDragged(*m_planeDragFrom, *to, PlaneDragPhase::Moved, m_state, m_host)) {
    updateViewZones();
  }
}

void CommandSession::planeDragReleased(const QPointF& position) {
  if (m_itemDragHeld) {
    m_itemDragHeld = false;
    const SelectionItem under = itemUnder(position);
    narrowItemDrag();
    finishItemDrag(under);
    return;
  }
  if (!m_planeDragFrom || !m_planeDragPlane) {
    return;
  }
  const gp_Pnt from = *m_planeDragFrom;
  const std::optional<gp_Pnt> to = m_host.viewer().planePoint(position, *m_planeDragPlane);
  m_planeDragFrom.reset();
  m_planeDragPlane.reset();
  if (!to) {
    // Let go where the plane is not seen: nothing chosen.
    if (!m_done) {
      m_def.planeDragged(from, from, PlaneDragPhase::Cancelled, m_state, m_host);
      updateViewZones();
    }
    return;
  }
  finishPlaneDrag(from, *to);
}

void CommandSession::finishPlaneDrag(const gp_Pnt& from, const gp_Pnt& to) {
  if (m_done) {
    return;
  }
  if (m_host.modelBusy()) {
    inputAction([this, from, to] { finishPlaneDrag(from, to); });
    return;
  }
  ++m_generation;
  const bool changed = m_def.planeDragged(from, to, PlaneDragPhase::Finished, m_state, m_host);
  updateViewZones();
  if (!changed) {
    return;
  }
  qDebug().noquote() << QStringLiteral("%1: the drag on its plane taken").arg(m_def.name);
  updateHighlights();
  inputsChanged();
}

// A drag over the items under the pointer (CommandDef::itemDragged,
// mitcad#4145): the same hook of the view as a drag on the command's plane.
SelectionItem CommandSession::itemUnder(const QPointF& position) {
  return m_host.viewer().itemAt(position).value_or(SelectionItem());
}

bool CommandSession::itemDragPressed(const QPointF& position) {
  m_itemDragKindsAsked = false;
  if (!m_def.itemDragged(itemUnder(position), PlaneDragPhase::Pressed, m_state, m_host)) {
    return false;
  }
  m_itemDragHeld = true;
  return true;
}

// The view also picks the kinds the drag asks for (CommandDef::itemDragKinds,
// mitcad#4413) from its first move on: a press and release without a move
// stays the click it was, picked as the input picks.
void CommandSession::widenItemDrag() {
  if (m_itemDragKindsAsked) {
    return;
  }
  m_itemDragKindsAsked = true;
  const InputDef* input = activeInput();
  if (!m_def.itemDragKinds || input == nullptr || input->type != InputDef::Type::Selection) {
    return;
  }
  const SelectFilter extra = m_def.itemDragKinds(m_state);
  if (!extra) {
    return;
  }
  const SelectFilter own = activeKinds(input);
  m_host.viewer().setPickFilter(own | extra, [this, input, own, extra](const SelectionItem& item) {
    if (own.testFlag(item.kind) && acceptsNow(input, item) && isReferable(item)) {
      return true;
    }
    return extra.testFlag(item.kind) && isReferable(item) &&
           (!m_def.itemDragTakes || m_def.itemDragTakes(item, m_state));
  });
  m_itemDragWidened = true;
}

void CommandSession::narrowItemDrag() {
  m_itemDragKindsAsked = false;
  if (!m_itemDragWidened) {
    return;
  }
  m_itemDragWidened = false;
  if (const InputDef* input = activeInput(); input != nullptr && !m_done) {
    applyPickFilter(input);
  }
}

void CommandSession::itemDragMoved(const QPointF& position) {
  if (m_done) {
    return;
  }
  widenItemDrag();
  // No model question here: the command changes its state from the item
  // under the pointer, the preview follows (throttled) and the markers are
  // drawn again where the model is free for them.
  if (!m_def.itemDragged(itemUnder(position), PlaneDragPhase::Moved, m_state, m_host)) {
    return;
  }
  if (!m_host.modelBusy()) {
    updateManipulators();
  }
  pointerPreview();
}

void CommandSession::finishItemDrag(const SelectionItem& under) {
  if (m_done) {
    return;
  }
  if (m_host.modelBusy()) {
    inputAction([this, under] { finishItemDrag(under); });
    return;
  }
  ++m_generation;
  if (!m_def.itemDragged(under, PlaneDragPhase::Finished, m_state, m_host)) {
    updateManipulators();
    return;
  }
  qDebug().noquote() << QStringLiteral("%1: the drag over the view taken").arg(m_def.name);
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  updateHighlights();
  inputsChanged();
}

void CommandSession::planeDragCancelled() {
  if (m_itemDragHeld) {
    m_itemDragHeld = false;
    narrowItemDrag();
    if (!m_done) {
      m_def.itemDragged(SelectionItem(), PlaneDragPhase::Cancelled, m_state, m_host);
      updateManipulators();
    }
    return;
  }
  const bool held = m_planeDragFrom.has_value();
  const gp_Pnt from = m_planeDragFrom.value_or(gp_Pnt());
  m_planeDragFrom.reset();
  m_planeDragPlane.reset();
  if (!held || m_done) {
    return;
  }
  m_def.planeDragged(from, from, PlaneDragPhase::Cancelled, m_state, m_host);
  updateViewZones();
}

void CommandSession::pointerPreview() {
  if (!m_def.lightPreview) {
    schedulePreview();
    return;
  }
  if (m_done || m_cancelRequested || m_committing || m_commitRequested || m_suspended) {
    return;
  }
  if (m_def.lightPreviewLive) {
    // Of the pointer alone (owner 14.11.2026): the feature's preview stays;
    // what costs nothing now, the light preview at once when live, else once
    // the pointer rests (each move starts the wait again). Calls that wait
    // for the model (a click) come before it.
    if (m_def.lightPreviewMoved) {
      m_def.lightPreviewMoved(m_state, m_host);
    }
    m_lightRestTimer.stop();
    if (!m_def.lightPreviewLive(m_state, m_host)) {
      m_lightRestTimer.start(kLightRestMs);
      updateManipulators();
    } else if (m_host.modelBusy() || m_asyncPending || m_host.idleCallsWaiting()) {
      m_lightRestTimer.start(kLightAgainMs);
      updateManipulators();
    } else {
      runLightPreview();
    }
    return;
  }
  // The feature's own preview once the pointer rests: each move starts
  // the wait again.
  m_refineTimer.stop();
  m_previewPauses = false;
  m_previewTimer.start(kPointerRestMs);
  if (m_host.modelBusy() || m_asyncPending) {
    return; // the next move, or the rest, shows it
  }
  if (!m_shownKey.isEmpty()) {
    // The feature's preview is of where the pointer was.
    clearPreview();
    m_shownKey.clear();
    m_previewOk = false;
  }
  runLightPreview();
}

void CommandSession::askHoverAtRest() {
  if (m_hoverAskedAtRest || !m_pointer || !m_def.hoverPreview || !m_def.cursorPlane ||
      !m_def.cursorPlane(m_state)) {
    return; // asked since the last move, or the command knows the item
  }
  m_hoverAskedAtRest = true;
  m_host.viewer().pickHoverAgain(*m_pointer);
}

void CommandSession::runLightPreview() {
  const Built built = m_def.lightPreview(m_state, m_host);
  bool ok = false;
  QString error = built.error;
  if (error.isEmpty()) {
    const QJsonObject command = isEditing() ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_feature")},
                                                          {QStringLiteral("uid"), m_editUid},
                                                          {QStringLiteral("def"), built.def}}
                                            : addFeatureCommand(built);
    if (m_def.lightPreviewLive && m_host.asynchronousPreviews()) {
      // It follows the pointer (mitcad#1952): computed beside the view,
      // which goes on; what is drawn stays until its answer.
      m_lightPending = true;
      if (m_host.modelPreviewAsync(compactJson(command), m_def.name, this,
                                   [this](const CommandHost::AsyncResult& result) { lightPreviewDone(result); })) {
        updateManipulators();
        return;
      }
      m_lightPending = false;
      m_lightRestTimer.start(kLightAgainMs); // the model was taken meanwhile
      return;
    }
    try {
      m_host.modelPreview(compactJson(command), m_def.name);
      ok = true;
    } catch (const std::exception& failure) {
      error = errorText(failure);
    }
  }
  if (m_def.lightPreviewShown) {
    m_def.lightPreviewShown(ok, error, m_state, m_host);
  }
  if (ok) {
    try {
      m_host.clearModelPreview(); // the command has read it
    } catch (const std::exception&) {
      // Nothing was held then.
    }
  }
  updateManipulators();
}

void CommandSession::lightPreviewDone(const CommandHost::AsyncResult& result) {
  m_lightPending = false;
  if (m_done) {
    return;
  }
  // Dropped for something newer (dropLightPreview), or OK or Cancel came:
  // what is drawn stays as it is.
  const bool wanted = !result.cancelled && !m_cancelRequested && !m_committing && !m_commitRequested && !m_suspended;
  if (wanted && m_def.lightPreviewShown) {
    m_def.lightPreviewShown(result.succeeded(), result.error, m_state, m_host);
  }
  if (result.succeeded()) {
    try {
      m_host.clearModelPreview(); // the command has read it
    } catch (const std::exception&) {
      // Nothing was held then.
    }
  }
  if (wanted) {
    updateManipulators();
  }
}

void CommandSession::dropLightPreview() {
  m_lightRestTimer.stop();
  if (m_lightPending) {
    m_host.cancelModelJob(); // its completion comes to lightPreviewDone
  }
}

// The view reports a click twice, here and by `picked` after it, both with
// the click's number; each is queued, and either may wait for the model
// (mitcad#1713: a click while the pointer's preview computed was taken by
// both, the second time as a click on the node the first had placed, which
// ended the item). Whichever takes the click marks its number, and the
// other report then leaves it.
void CommandSession::clickedAt(const QPointF& position, Qt::KeyboardModifiers modifiers, quint64 click,
                               const Selection& items) {
  if (m_done || !m_def.cursorPlane || !m_def.cursorPlaneClicked) {
    return;
  }
  if (commitCameBefore(click)) {
    return; // OK was pressed first (mitcad#7012)
  }
  if (m_host.modelBusy()) {
    inputAction([this, position, modifiers, click, items] { clickedAt(position, modifiers, click, items); });
    return;
  }
  if (click != 0 && click == m_clickTaken) {
    return; // its pick took it
  }
  ++m_takingInputs;
  const auto taken = qScopeGuard([this] { inputTaken(); });
  const InputDef* input = activeInput();
  // What the pick input takes under the click is its pick, also when the
  // click itself picked nothing (the view's detection is cleared while the
  // preview under a resting pointer is computed). Asked before the plane:
  // the frame that takes the click reports it before the hover it cleared,
  // so that the command may still know the item under the pointer and have
  // no plane, and `picked`, with nothing picked, refused the item as if the
  // input did not take it (mitcad#6235: Flex's second node lost with
  // "select Route").
  if (input != nullptr && items.isEmpty()) {
    if (const std::optional<SelectionItem> item = m_host.viewer().itemAtKeys(position, modifiers);
        item && item->at && acceptsNow(input, *item)) {
      qDebug().noquote() << QStringLiteral("%1: the click on %2 is its pick").arg(m_def.name, item->logDescription());
      m_clickTaken = click;
      picked(Selection{*item}, modifiers, false);
      return;
    }
  }
  const std::optional<gp_Ax3> plane = m_def.cursorPlane(m_state);
  if (!plane) {
    return; // the pick input takes the click as usual
  }
  // A command whose plane is only for clicks off the model (Flex's free
  // nodes, mitcad#1713): what the click itself picked, if the input takes
  // it, is the click's, which `picked` takes (the hover that would have
  // said so was not known yet).
  if (input != nullptr) {
    for (const SelectionItem& item : items) {
      if (item.at && acceptsNow(input, item) && referable(item)) {
        qDebug().noquote() << QStringLiteral("%1: the click picked %2").arg(m_def.name, item.logDescription());
        return;
      }
    }
  }
  const std::optional<gp_Pnt> point = m_host.viewer().planePoint(position, *plane);
  if (!point) {
    qDebug().noquote() << QStringLiteral("%1: the click is not on the plane").arg(m_def.name);
    return;
  }
  m_clickTaken = click;
  ++m_generation;
  if (!m_def.cursorPlaneClicked(*point, m_state, m_host)) {
    return;
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  updateHighlights();
  inputsChanged();
  // Shift + click: the point and OK in one, as on a pick input that places
  // (InputDef::shiftClickApplies, mitcad#451). Not where Shift is the live
  // light preview's (CommandDef::lightPreviewLive, Flex: owner 14.11.2026).
  if (wholePickSelectionKeys(modifiers).testFlag(Qt::ShiftModifier) && !modifiers.testFlag(Qt::ControlModifier) && !m_done &&
      !m_def.lightPreviewLive) {
    qDebug().noquote() << QStringLiteral("%1: Shift+click on the plane places at once").arg(m_def.name);
    commit();
    return;
  }
  // A click that ends the command (CommandDef::clickConfirms, mitcad#1713:
  // a double click at a route's last node).
  if (!m_done && m_def.clickConfirms && m_def.clickConfirms(m_state)) {
    qDebug().noquote() << QStringLiteral("%1: the click on the plane confirms").arg(m_def.name);
    commit();
  }
}

QStringList CommandSession::hoverChain(const SelectionItem& item) {
  const bool faces = item.kind == SelectKind::Face;
  const QString what = faces ? QStringLiteral("faces") : QStringLiteral("edges");
  const QString key = item.owner + QLatin1Char('/') + what;
  auto known = m_chains.constFind(key);
  if (known == m_chains.cend()) {
    if (m_host.modelBusy()) {
      // Asked again once the model is free; the item alone meanwhile.
      m_host.whenIdle(this, [this] { if (!m_done) { updateHoverChain(); } });
      return {item.name};
    }
    QHash<QString, QStringList> chains;
    QElapsedTimer timer;
    timer.start();
    try {
      QJsonObject request{{QStringLiteral("query"), QStringLiteral("tangent_chains")},
                          {QStringLiteral("body"), item.owner}};
      if (faces) {
        request.insert(QStringLiteral("faces"), true);
      }
      const QJsonArray found = m_host.queryObject(request).value(QStringLiteral("chains")).toArray();
      for (const QJsonValue& value : found) {
        QStringList chain;
        for (const QJsonValue& name : value.toArray()) {
          chain << name.toString();
        }
        for (const QString& name : chain) {
          chains.insert(name, chain);
        }
      }
      const qint64 ms = timer.elapsed();
      qDebug().noquote() << QStringLiteral("Tangent chains of %1 (%2): %3 in %4 ms%5")
                                .arg(item.owner, what)
                                .arg(found.size())
                                .arg(ms)
                                .arg(ms > kSlowChainsMs ? QStringLiteral(" (slow)") : QString());
    } catch (const std::exception& error) {
      // The hover then shows the item alone over this body.
      qWarning().noquote() << QStringLiteral("Tangent chains of %1 (%2) failed after %3 ms: %4")
                                  .arg(item.owner, what)
                                  .arg(timer.elapsed())
                                  .arg(logname::text(QString::fromUtf8(error.what())));
      chains.clear();
    }
    known = m_chains.insert(key, chains);
  }
  return known->value(item.name, QStringList{item.name});
}

void CommandSession::updateHoverChain() {
  if (m_done) {
    return;
  }
  const InputDef* input = activeInput();
  const SelectionItem& item = m_hovered;
  if (input != nullptr && input->wholeThings) {
    showWholeThing(*input, item); // mitcad#7845
    return;
  }
  // A free edge with Whole Opening on (mitcad#1955): the hover shows the
  // whole opening a click takes, the edge under the pointer the view's own.
  if (input != nullptr && isFreeEdge(item) && input->takesWholeOpenings(m_state)) {
    const SelectionItem whole = wholeOpeningItem(item);
    const QString key = QStringList{item.occurrence, item.owner, whole.name}.join(QLatin1Char('|'));
    if (key != m_chainKey) {
      m_chainKey = key;
      m_chainShape = m_host.itemShape(whole);
      m_host.viewer().setHoverChain(m_chainShape, item);
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    if (!m_chainShape.IsNull()) {
      TopExp::MapShapes(m_chainShape, TopAbs_EDGE, edges);
    }
    const QString line = QStringLiteral("Hover opening: %1 edge(s) of %2").arg(edges.Extent()).arg(item.owner);
    if (line != m_loggedHover) {
      m_loggedHover = line;
      qDebug().noquote() << line;
    }
    return;
  }
  QStringList chain;
  if (input != nullptr && item.isValid() && !item.owner.isEmpty() && !item.name.isEmpty() &&
      (item.kind == SelectKind::Edge || item.kind == SelectKind::Face) && input->chainKinds.testFlag(item.kind)) {
    const bool chained = !input->chainCheck.isEmpty() && m_state.checked(input->chainCheck) &&
                         (!input->chainWhen || input->chainWhen(m_state));
    chain = chained ? hoverChain(item) : QStringList{item.name};
  }
  // The rest of the chain, the item under the mouse left to the view's own
  // hover.
  const QString key = chain.size() > 1 ? QStringList{item.occurrence, item.owner, item.name}.join(QLatin1Char('|'))
                                       : QString();
  if (key != m_chainKey) {
    m_chainKey = key;
    m_chainShape.Nullify();
    if (!key.isEmpty()) {
      BRep_Builder builder;
      TopoDS_Compound compound;
      builder.MakeCompound(compound);
      for (const QString& name : chain) {
        if (name == item.name) {
          continue;
        }
        const TopoDS_Shape shape = m_host.itemShape(SelectionItem{item.kind, item.owner, name, QString(), item.occurrence});
        if (!shape.IsNull()) {
          builder.Add(compound, shape);
        }
      }
      m_chainShape = compound;
    }
    m_host.viewer().setHoverChain(m_chainShape, item);
  }
  // For UI tests: how many edges or faces the hover shows.
  const QString line =
      chain.isEmpty()
          ? QString()
          : QStringLiteral("Hover chain: %1 %2 of %3")
                .arg(chain.size())
                .arg(item.kind == SelectKind::Face ? QStringLiteral("face(s)") : QStringLiteral("edge(s)"), item.owner);
  if (line != m_loggedHover) {
    m_loggedHover = line;
    if (!line.isEmpty()) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
