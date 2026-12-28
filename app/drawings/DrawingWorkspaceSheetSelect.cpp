// SPDX-License-Identifier: MIT
// The 2D drafting entities of a drawing's sheet picked with no command
// running (mitcad#7453, app/command-notes/drafting-on-a-sheet.md): a placed
// symbol, a polyline, a hatch and what else of the paper space the sheet
// does not list as an item of its own (its lines, arcs, circles and texts
// are, and select as annotations do). The one under the pointer shows
// hovered (`drafting_pick` with `beside_items`), a click selects it through
// the model's `drafting_select` by the click rule of the preference, a drag
// moves the selection by the drafting Move command, the pressed entity's
// insertion point (else its grip nearest the press) on the drafting's
// snaps, and a press on a grip starts Grip Edit there, a drag from it one
// step. The selection's highlight and grips are drawn over the sheet, the
// panel shows its Properties, Delete erases it. The sheet's own selection
// and this one exclude each other. Logs (for the UI tests): "Drafting hover
// on the sheet: INSERT 2A" (or "none") when it changes, "Drafting selection
// shown on the sheet: <n> selected, <g> grips, <d> drawn" when it changes,
// "Drafting drag on the sheet from <x>,<y>" when a drag starts the Move.
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonValue>
#include <QKeyEvent>
#include <QLineEdit>

#include "../browser/DocumentHost.hpp"
#include "DraftBackground.hpp"
#include "DraftCommandLine.hpp"
#include "DraftSnap.hpp"
#include "DrawingSheetView.hpp"
#include "ViewName.hpp"

namespace mitcad::drawings {
namespace {

// How far a click reaches, in pixels, and a grip beyond its square: as in
// the Model tab (DrawingWorkspaceSelect.cpp).
constexpr double kPickPixels = 5.0;
constexpr double kGripSlackPixels = 2.0;
// The highlight asked at this pixel (sheet millimetres), as the sheet's
// drafting tiles are: the sheet's zoom asks nothing.
constexpr double kSheetPixel = 0.05;

QString number(double value) { return QString::number(value, 'g', 10); }

} // namespace

QRectF DrawingWorkspace::sheetDraftWindow() const {
  // The paper and as much again round it, as refreshDrafting's.
  const double w = m_shownSheet.value(QStringLiteral("width")).toDouble(297.0);
  const double h = m_shownSheet.value(QStringLiteral("height")).toDouble(210.0);
  return QRectF(-w, -h, 3.0 * w, 3.0 * h);
}

bool DrawingWorkspace::sheetDraftSelects() const {
  return isOpen() && !m_modelShown && !m_cutSheet && m_tool == nullptr && !m_blockEditor && m_reattach == 0 &&
         m_convertView == 0 && m_insideViewport == 0 && m_frameDragView == 0 && openSketchView() <= 0 &&
         !m_symbolBasePicked && m_draftLine != nullptr && m_draftLine->runningCommand().isEmpty() &&
         m_paperTiles.tileCount() > 0;
}

bool DrawingWorkspace::sheetSelectionShown() const {
  return m_sheetSelection.count > 0 && m_sheetSelectionKey == sheetKey();
}

QJsonObject DrawingWorkspace::sheetDraftAt(const QPointF& at, double pixel, bool highlight) const {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("tolerance"), kPickPixels * pixel},
                    {QStringLiteral("beside_items"), true}};
  if (highlight) {
    const QRectF window = sheetDraftWindow();
    query.insert(QStringLiteral("window"), QJsonArray{QJsonArray{window.left(), window.top()},
                                                      QJsonArray{window.right(), window.bottom()}});
    query.insert(QStringLiteral("pixel"), kSheetPixel);
  }
  return draftingQuery(query);
}

std::optional<int> DrawingWorkspace::sheetGripAt(const QPointF& at, double pixel) const {
  if (!sheetSelectionShown()) {
    return std::nullopt;
  }
  return draftGripNear(m_sheetSelection.grips, at, (kGripPixels / 2.0 + kGripSlackPixels) * pixel);
}

bool DrawingWorkspace::sheetDraftSelect(const QString& how, const QStringList& handles) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_select")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("sheet"), m_sheet},
                      {QStringLiteral("how"), how}};
  if (!handles.isEmpty()) {
    command.insert(QStringLiteral("handles"), QJsonArray::fromStringList(handles));
  }
  m_draftClick.reset();
  return draftSelect(command, nullptr);
}

void DrawingWorkspace::clearSheetSelection() {
  if (sheetSelectionShown() && sheetDraftSelects()) {
    sheetDraftSelect(QStringLiteral("clear"), {});
  }
}

bool DrawingWorkspace::sheetDraftTake(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers) {
  m_sheetDrag.reset();
  if (!sheetDraftSelects()) {
    return false;
  }
  if (m_host.modelHeld()) {
    // A job holds the model: the entity shown hovered is selected once it
    // is idle, nothing is dragged meanwhile.
    const QString handle = m_sheetHover;
    if (handle.isEmpty() || !draftInputWaits([this, handle] {
          if (sheetDraftSelects()) {
            m_sheetView->clearSelection();
            sheetDraftSelect(QStringLiteral("set"), {handle});
          }
        })) {
      return false;
    }
    m_sheetDrag = SheetDraftDrag();
    m_sheetDrag->failed = true;
    return true;
  }
  const bool ctrl = modifiers.testFlag(Qt::ControlModifier);
  const bool shift = modifiers.testFlag(Qt::ShiftModifier);
  const bool classic = classicDraftSelection();
  SheetDraftDrag drag;
  drag.from = at;
  const std::optional<int> pressedGrip = ctrl ? std::nullopt : sheetGripAt(at, pixel);
  if (pressedGrip) {
    const DraftGrip grip = m_sheetSelection.grips.at(*pressedGrip);
    qDebug().noquote() << QStringLiteral("Drafting grip edit at %1,%2 (%3)")
                              .arg(number(grip.at.x()), number(grip.at.y()), grip.kind);
    m_sheetHotGrip.reset();
    drag.grip = true;
    drag.base = grip.at;
    drag.handles = m_sheetSelection.handles;
    // Grip Edit takes the selection at once, then the hot grip.
    m_draftLine->giveText(QStringLiteral("grip_edit"));
    if (m_draftLine->runningCommand() == QLatin1String("grip_edit") && draftAsksPoint()) {
      m_draftLine->givePoint(grip.at);
    }
    drag.started = m_draftLine->runningCommand() == QLatin1String("grip_edit") && draftAsksPoint();
    drag.failed = !drag.started;
    if (drag.started) {
      m_sheetReselect = drag.handles;
      // By its insertion point the entity moves whole: not onto where it
      // was.
      if (grip.kind == QLatin1String("insertion")) {
        m_sheetMoving = {grip.handle};
      }
    }
    m_sheetDrag = drag;
    return true;
  }
  const QString handle = sheetDraftAt(at, pixel, false)
                             .value(QStringLiteral("entity"))
                             .toObject()
                             .value(QStringLiteral("handle"))
                             .toString();
  if (handle.isEmpty()) {
    // Beside them all: a plain click lets them go, as a click on the blank
    // sheet does; what the sheet has there is its own.
    if (!ctrl && !shift && !classic) {
      clearSheetSelection();
    }
    return false;
  }
  drag.pressed = handle;
  const bool selected = sheetSelectionShown() && m_sheetSelection.handles.contains(handle);
  // One selection on the sheet: its own goes.
  m_sheetView->clearSelection();
  if (ctrl) {
    // At the press, as the sheet's own items; nothing to drag.
    drag.failed = true;
    sheetDraftSelect(selected && !classic ? QStringLiteral("remove") : QStringLiteral("add"), {handle});
  } else if (shift) {
    // On the release: a Shift drag moves it freely.
    drag.handles = selected ? m_sheetSelection.handles : QStringList{handle};
    drag.toggle = true;
  } else if (selected) {
    drag.handles = m_sheetSelection.handles;
    drag.alone = !classic && drag.handles.size() > 1;
  } else if (classic && sheetSelectionShown()) {
    drag.handles = m_sheetSelection.handles;
    drag.handles.append(handle);
    drag.failed = !sheetDraftSelect(QStringLiteral("add"), {handle});
  } else {
    drag.handles = {handle};
    drag.failed = !sheetDraftSelect(QStringLiteral("set"), {handle});
  }
  m_sheetDrag = drag;
  return true;
}

bool DrawingWorkspace::startSheetMove() {
  SheetDraftDrag drag = *m_sheetDrag;
  // Move takes the space's selection at once.
  if (!sheetSelectionShown() || m_sheetSelection.handles != drag.handles) {
    if (!sheetDraftSelect(QStringLiteral("set"), drag.handles)) {
      m_sheetDrag->failed = true;
      return false;
    }
    refreshSheetSelection();
  }
  // The point that snaps: a symbol's insertion point; of an entity without
  // one its grip nearest the press.
  drag.base = drag.from;
  double nearest = std::numeric_limits<double>::infinity();
  for (const DraftGrip& grip : std::as_const(m_sheetSelection.grips)) {
    if (grip.handle != drag.pressed) {
      continue;
    }
    if (grip.kind == QLatin1String("insertion")) {
      drag.base = grip.at;
      break;
    }
    const double apart = std::hypot(grip.at.x() - drag.from.x(), grip.at.y() - drag.from.y());
    if (apart < nearest) {
      nearest = apart;
      drag.base = grip.at;
    }
  }
  qDebug().noquote()
      << QStringLiteral("Drafting drag on the sheet from %1,%2").arg(number(drag.base.x()), number(drag.base.y()));
  m_draftLine->giveText(QStringLiteral("move"));
  const auto asksPoint = [this] {
    return m_draftLine->runningCommand() == QLatin1String("move") && draftAsksPoint();
  };
  if (asksPoint()) {
    m_draftLine->givePoint(drag.base);
  }
  drag.started = asksPoint();
  drag.failed = !drag.started;
  if (drag.started) {
    m_sheetMoving = drag.handles;
    m_sheetReselect = drag.handles;
  } else if (!m_draftLine->runningCommand().isEmpty()) {
    // Refused (the line says why): nothing moves.
    m_draftLine->cancel();
  }
  m_sheetDrag = drag;
  return drag.started;
}

void DrawingWorkspace::sheetDraftDragged(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers) {
  // While a job holds the model the drag waits for its next move.
  if (!m_sheetDrag || m_sheetDrag->failed || m_host.modelHeld() || (!m_sheetDrag->started && !startSheetMove())) {
    return;
  }
  m_draftFree = DrawingSheetView::dragsFreely(modifiers);
  m_draftSnapper->move(m_sheetDrag->base + (at - m_sheetDrag->from), pixel);
}

void DrawingWorkspace::sheetDraftDropped(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers,
                                         bool moved) {
  const std::optional<SheetDraftDrag> drag = std::exchange(m_sheetDrag, std::nullopt);
  if (!drag || drag->failed) {
    return;
  }
  if (!moved) {
    // A grip pressed and let go: Grip Edit goes on, its point a click.
    if (drag->grip || !sheetDraftSelects()) {
      return;
    }
    if (drag->toggle) {
      const bool selected = sheetSelectionShown() && m_sheetSelection.handles.contains(drag->pressed);
      if (selected || !classicDraftSelection()) {
        sheetDraftSelect(selected ? QStringLiteral("remove") : QStringLiteral("add"), {drag->pressed});
      }
    } else if (drag->alone) {
      sheetDraftSelect(QStringLiteral("set"), {drag->pressed});
    }
    return;
  }
  if (!drag->started) {
    return; // the model was held all the way
  }
  m_draftFree = DrawingSheetView::dragsFreely(modifiers);
  draftSnapPress(m_draftSnapper, drag->base + (at - drag->from), pixel, true);
}

void DrawingWorkspace::sheetDraftDragCancelled() {
  const std::optional<SheetDraftDrag> drag = std::exchange(m_sheetDrag, std::nullopt);
  if (drag && drag->started) {
    m_draftLine->cancel();
  }
}

void DrawingWorkspace::sheetDraftCommandEnded() {
  m_sheetMoving.clear();
  if (m_sheetReselect.isEmpty()) {
    return;
  }
  // What was dragged stays selected, dropped or not.
  const QStringList handles = std::exchange(m_sheetReselect, QStringList());
  afterEvent([this, handles, key = sheetKey()] {
    if (sheetDraftSelects() && sheetKey() == key) {
      sheetDraftSelect(QStringLiteral("set"), handles);
    }
  });
}

bool DrawingWorkspace::sheetDraftHover(const std::optional<QPointF>& at, double pixel) {
  QString handle;
  std::optional<int> hot;
  // While a job holds the model what shows hovered stays.
  if (at && m_host.modelHeld()) {
    return !m_sheetHover.isEmpty();
  }
  if (at && sheetDraftSelects()) {
    hot = sheetGripAt(*at, pixel);
    const QJsonObject answer = sheetDraftAt(*at, pixel, true);
    const QJsonObject entity = answer.value(QStringLiteral("entity")).toObject();
    handle = entity.value(QStringLiteral("handle")).toString();
    if (!handle.isEmpty() && handle != m_sheetHover) {
      m_sheetHoverState = DraftSelectionState::fromAnswer(answer);
      qDebug().noquote() << QStringLiteral("Drafting hover on the sheet: %1 %2")
                                .arg(entity.value(QStringLiteral("type")).toString(), handle);
    }
  }
  if (handle.isEmpty() && !m_sheetHover.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drafting hover on the sheet: none");
    m_sheetHoverState = DraftSelectionState();
  }
  if (handle != m_sheetHover || hot != m_sheetHotGrip) {
    m_sheetHover = handle;
    m_sheetHotGrip = hot;
    m_sheetView->update();
  }
  return !handle.isEmpty() || hot.has_value();
}

bool DrawingWorkspace::sheetDraftMenu(const QPointF& at, double pixel) {
  m_menuOnDraft = false;
  if (!sheetDraftSelects() || m_host.modelHeld()) {
    return false;
  }
  const QString handle = sheetDraftAt(at, pixel, false)
                             .value(QStringLiteral("entity"))
                             .toObject()
                             .value(QStringLiteral("handle"))
                             .toString();
  if (handle.isEmpty()) {
    return false;
  }
  m_sheetView->clearSelection();
  // One of several selected: the menu is theirs.
  if (!sheetSelectionShown() || !m_sheetSelection.handles.contains(handle)) {
    sheetDraftSelect(QStringLiteral("set"), {handle});
  }
  m_menuOnDraft = true;
  return true;
}

bool DrawingWorkspace::sheetDraftErase() {
  if (!sheetSelectionShown() || !sheetDraftSelects()) {
    return false;
  }
  eraseDraftSelection();
  return true;
}

bool DrawingWorkspace::sheetDraftKey(QKeyEvent* event) {
  // The line's own handling of it, the sheet keeping the keys.
  return QCoreApplication::sendEvent(m_draftLine->field(), event);
}

void DrawingWorkspace::sheetSelectionChanged() {
  if (m_modelShown || !isOpen() || m_cutSheet || m_sheetSelectionPending || m_plot.active ||
      m_link.tool != LinkTool::None || (m_paperTiles.tileCount() == 0 && m_sheetSelection.count == 0)) {
    return;
  }
  m_sheetSelectionPending = true;
  afterEvent([this] {
    m_sheetSelectionPending = false;
    refreshSheetSelection();
  });
}

void DrawingWorkspace::refreshSheetSelection() {
  if (!isOpen() || m_modelShown || m_cutSheet || m_draftLine == nullptr) {
    return;
  }
  if (m_host.modelHeld()) {
    // Asked once the job is done.
    if (!m_sheetSelectionPending) {
      m_sheetSelectionPending = true;
      m_host.whenIdle(this, [this] {
        m_sheetSelectionPending = false;
        refreshSheetSelection();
      });
    }
    return;
  }
  const QStringList before = sheetSelectionShown() ? m_sheetSelection.handles : QStringList();
  const DraftSelectSpace space{m_drawing, m_sheet};
  m_sheetSelection =
      DraftSelectionState::fromAnswer(draftingQuery(draftSelectionQuery(space, sheetDraftWindow(), kSheetPixel)));
  m_sheetSelectionKey = sheetKey();
  m_sheetHotGrip.reset();
  const QString line = QStringLiteral("Drafting selection shown on the sheet: %1 selected, %2 grips, %3 drawn")
                           .arg(m_sheetSelection.count)
                           .arg(m_sheetSelection.grips.size())
                           .arg(m_sheetSelection.drawn);
  // Said once for each change; nothing selected only after something was.
  if (line != m_loggedSheetSelection && (m_sheetSelection.count > 0 || !m_loggedSheetSelection.isEmpty())) {
    m_loggedSheetSelection = m_sheetSelection.count > 0 ? line : QString();
    qDebug().noquote() << line;
  }
  m_sheetView->update();
  // The panel shows its Properties; a command's steps keep it as it is.
  if (m_sheetSelection.handles != before && m_tool == nullptr && m_draftLine->runningCommand().isEmpty()) {
    fillPanel();
  }
}

void DrawingWorkspace::dropSheetHover() {
  if (m_sheetHover.isEmpty() && !m_sheetHotGrip) {
    return;
  }
  m_sheetHover.clear();
  m_sheetHotGrip.reset();
  m_sheetHoverState = DraftSelectionState();
  m_sheetView->update();
}

void DrawingWorkspace::dropSheetSelection() {
  dropSheetHover();
  m_sheetSelection = DraftSelectionState();
  m_sheetSelectionKey.clear();
  m_loggedSheetSelection.clear();
  m_sheetDrag.reset();
  m_sheetMoving.clear();
  m_sheetReselect.clear();
  m_menuOnDraft = false;
}

bool DrawingWorkspace::addSheetPropertiesSection() {
  if (!sheetSelectionShown()) {
    return false;
  }
  return addDraftProperties(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_properties")},
                                        {QStringLiteral("drawing"), m_drawing},
                                        {QStringLiteral("sheet"), m_sheet},
                                        {QStringLiteral("selected"), true}},
                            m_sheet);
}

void DrawingWorkspace::paintSheetSelection(QPainter& painter,
                                           const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (!isOpen() || m_modelShown || m_cutSheet) {
    return;
  }
  // The roles' variants by the paper's color (mitcad#5227).
  const DraftMarkColors marks = draftMarkColors(m_sheetView->paperColor());
  if (sheetSelectionShown()) {
    paintDraftSelection(painter, m_sheetSelection, toWidget, marks.select, marks.hover, m_sheetHotGrip);
  }
  // What a click would take, over it unless it is selected.
  if (!m_sheetHover.isEmpty() && sheetDraftSelects() &&
      !(sheetSelectionShown() && m_sheetSelection.handles.contains(m_sheetHover))) {
    paintDraftSelection(painter, m_sheetHoverState, toWidget, marks.hover, marks.hover, std::nullopt);
  }
}

bool DrawingWorkspace::draftSnapsOnViews() const {
  // A drafting command's point on a sheet snaps to its views' points (what
  // draftSnapQuery asks as `sheet_snaps`): not the app's own commands on
  // the line, nor Export as Symbol's base point.
  return isOpen() && !m_modelShown && !m_cutSheet && !m_symbolBasePicked && !m_plot.active &&
         m_link.tool == LinkTool::None && draftAsksPoint();
}

void DrawingWorkspace::prepareDraftSnaps() {
  if (m_draftLine->runningCommand().isEmpty()) {
    m_draftPicksPrepared = false;
    return;
  }
  if (m_draftPicksPrepared || m_tool != nullptr || !draftSnapsOnViews()) {
    return;
  }
  // Once for each command: what the views' points are is worked out ahead
  // in a job, which gives way to the snaps (as for Line, mitcad#5041).
  m_draftPicksPrepared = true;
  const QJsonArray views = m_shownSheet.value(QStringLiteral("views")).toArray();
  if (std::all_of(views.begin(), views.end(), [](const QJsonValue& v) { return showsModelSpace(v.toObject()); })) {
    return;
  }
  const int generation = m_prepareGeneration;
  afterEvent([this, generation] { preparePicks(generation); });
}

} // namespace mitcad::drawings
