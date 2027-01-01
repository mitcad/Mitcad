// SPDX-License-Identifier: MIT
// Drawing sketches (mitcad#5811, app/COMMANDS.md "Drawing sketches"): a
// view's parametric sketch opened for editing on the sheet, its sketch
// tools' edits made one undo step by Finish Sketch, taken back by Cancel
// Sketch, and its eye in the Drawings card. The model keeps and draws the
// sketch (`edit_drawing_sketch`, core/model-api/src/drawing_sketches.rs);
// the session here is which sketch the tools edit (DrawingTools.hpp,
// SketchSession) and the undo depth it was opened at. Each window has its
// own, and an edit of the drawing that is not the sketch's finishes it
// first (mitcad#6820, beforeCommands).
//
// The editing overlays of the open sketch (mitcad#5832, app/COMMANDS.md
// "Drawing sketches: editing overlays on the sheet"): the sketch's
// `drawing_sketch` answer (its curves, points, `marks` and `free`) drawn
// over the sheet (DrawingSketchOverlay.hpp, DraftConstraintMarks.hpp), a
// free point dragged, a mark picked and deleted, a dimension's value
// edited in place, each an `edit_drawing_sketch` step that Finish Sketch
// merges and Cancel Sketch takes back with the rest.
//
// A dragged point follows the pointer live (mitcad#5837): a `move` edit
// for each move of the pointer, the drag's edits merged into one undo step
// (`Drag in Sketch1`) when it is released and taken back by Esc.
#include <QDebug>
#include <QEvent>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QStringList>
#include <cmath>
#include <exception>
#include <functional>
#include <utility>

#include "../browser/DocumentHost.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UndoSteps.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/SelectionLook.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"
#include "DrawingTools.hpp"
#include "DrawingWorkspace.hpp"

namespace mitcad::drawings {
namespace {

// The sheet's presses, moves, releases, double-clicks and keys for the
// open sketch's overlays: each callback says whether it took the event
// (the sheet then does not get it, nor the release after a press taken).
class SketchOverlayHook : public QObject {
public:
  struct Calls {
    std::function<bool(QPointF)> press;
    std::function<bool(QPointF)> move;
    std::function<bool(QPointF)> release;
    std::function<bool(QPointF)> doubleClick;
    std::function<bool(int)> key;
  };
  SketchOverlayHook(QWidget* sheet, Calls calls) : QObject(sheet), sheet_(sheet), calls_(std::move(calls)) {
    sheet->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched != sheet_) {
      return QObject::eventFilter(watched, event);
    }
    switch (event->type()) {
    case QEvent::MouseMove:
      if (calls_.move(static_cast<QMouseEvent*>(event)->position())) {
        return true;
      }
      break;
    case QEvent::MouseButtonPress: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton && calls_.press(mouse->position())) {
        swallowRelease_ = true;
        return true;
      }
      break;
    }
    case QEvent::MouseButtonDblClick: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton && calls_.doubleClick(mouse->position())) {
        swallowRelease_ = true;
        return true;
      }
      break;
    }
    case QEvent::MouseButtonRelease: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (swallowRelease_ && mouse->button() == Qt::LeftButton) {
        swallowRelease_ = false;
        calls_.release(mouse->position());
        return true;
      }
      break;
    }
    case QEvent::KeyPress: {
      const auto* key = static_cast<QKeyEvent*>(event);
      if ((key->modifiers() == Qt::NoModifier || key->modifiers() == Qt::KeypadModifier) &&
          calls_.key(key->key())) {
        return true;
      }
      break;
    }
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QWidget* sheet_;
  Calls calls_;
  bool swallowRelease_ = false;
};

// The sheet (index) a view lies on in the `drawing` answer, -1 when none.
int sheetOfView(const QJsonObject& answer, int view) {
  const QJsonArray sheets = answer.value(QStringLiteral("sheets")).toArray();
  for (int s = 0; s < sheets.size(); ++s) {
    for (const QJsonValue& v : sheets.at(s).toObject().value(QStringLiteral("views")).toArray()) {
      if (v.toObject().value(QStringLiteral("id")).toInt() == view) {
        return s;
      }
    }
  }
  return -1;
}

// The model's undo depth now, or -1 when it cannot be asked.
int undoDepthOf(const DocumentHost& host) {
  try {
    refuseWhileHeld(host);
    return host.model()
        .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt(-1);
  } catch (const std::exception&) {
    return -1;
  }
}

// A sketch's name as the `drawing` query lists it under its view.
QString sketchName(const QJsonObject& answer, int view, int sketch) {
  for (const QJsonValue& sheet : answer.value(QStringLiteral("sheets")).toArray()) {
    for (const QJsonValue& v : sheet.toObject().value(QStringLiteral("views")).toArray()) {
      const QJsonObject json = v.toObject();
      if (json.value(QStringLiteral("id")).toInt() != view) {
        continue;
      }
      for (const QJsonValue& s : json.value(QStringLiteral("sketches")).toArray()) {
        if (s.toObject().value(QStringLiteral("id")).toInt() == sketch) {
          return s.toObject().value(QStringLiteral("name")).toString();
        }
      }
    }
  }
  return QString();
}

} // namespace

void DrawingWorkspace::editDrawingSketch(const QString& drawing, int sheet, int view, int sketch) {
  if (!isOpen() || drawing != m_drawing || view <= 0 || sketch <= 0) {
    return;
  }
  // Another sketch open: finished first, as its own step.
  if (activeSketch().view > 0) {
    finishDrawingSketch();
  }
  if (sheet >= 0 && (sheet != m_sheet || m_modelShown) && !chooseSheet(sheet)) {
    return; // the title block edited there was refused (mitcad#6418)
  }
  // A tool of the drawing's still on ends: the sheet's clicks are the
  // sketch's now (mitcad#6819).
  if (m_tool != nullptr) {
    setTool(nullptr);
  }
  SketchSession session;
  session.drawing = drawing;
  session.view = view;
  session.sketch = sketch;
  session.name = sketchName(m_answer, view, sketch);
  if (session.name.isEmpty()) {
    session.name = tr("Sketch%1").arg(sketch);
  }
  session.drawingName = m_name;
  session.enterDepth = undoDepthOf(m_host);
  session.topDepth = session.enterDepth;
  setActiveSketch(session);
  qDebug().noquote() << QStringLiteral("Drawing sketch opened: %1 in view %2").arg(session.name).arg(view);
  // Its editing overlays (mitcad#5832).
  refreshSketchOverlay();
  setStatus(tr("Editing %1: draw, constrain and dimension it with the sketch tools, then Finish Sketch.")
                .arg(session.name),
            false);
  // The Design sketch editor takes it on the sheet (mitcad#5845).
  emit drawingSketchOpened(drawing, view, sketch);
}

void DrawingWorkspace::setSketchEditor(bool open, std::function<void(QPainter&)> paint) {
  m_sketchEditorOpen = open;
  m_sketchEditorPaint = open ? std::move(paint) : std::function<void(QPainter&)>();
  // The drawing's own handles and marks give way to the editor's.
  m_sketchMarkPicked.clear();
  m_sketchMarkHovered.clear();
  m_sketchHandleHovered.clear();
  if (m_sketchPaletteColumn != nullptr) {
    m_sketchPaletteColumn->setVisible(open);
  }
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
}

void DrawingWorkspace::endSketchTool() {
  if (m_tool != nullptr && isSketchTool(m_tool->id)) {
    setTool(nullptr);
  }
}

int DrawingWorkspace::openSketchView() const { return activeSketch().view; }

QString DrawingWorkspace::openSketchName() const { return activeSketch().name; }

void DrawingWorkspace::finishDrawingSketch() {
  const SketchSession session = activeSketch();
  if (session.view <= 0) {
    return;
  }
  setActiveSketch(SketchSession{});
  // The Design sketch editor ends first (mitcad#5845): what its tool has
  // pending is not committed after the steps are merged.
  emit drawingSketchClosed();
  endSketchTool();
  const int depth = undoDepthOf(m_host);
  // What was made in it: one undo step under its name.
  if (session.enterDepth >= 0 && depth > session.enterDepth + 1) {
    run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                    {QStringLiteral("depth"), session.enterDepth},
                    {QStringLiteral("label"), tr("Edit %1").arg(session.name)}});
  }
  refreshSketchOverlay();
  qDebug().noquote() << QStringLiteral("Drawing sketch finished: %1").arg(session.name);
  setStatus(tr("%1 finished.").arg(session.name), false);
}

void DrawingWorkspace::leaveOpenSketch(const QString& why) {
  if (activeSketch().view <= 0) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing sketch left for %1: %2").arg(why, activeSketch().name);
  finishDrawingSketch();
}

void DrawingWorkspace::afterOpenSketch(const QString& tool, std::function<void()> start) {
  if (!m_sketchEditorOpen) {
    start();
    return;
  }
  // Once the model is idle: the sketch's steps are counted from the undo
  // depth.
  onceReadable(m_host, this, [this, tool, start = std::move(start)] {
    if (!isOpen()) {
      return;
    }
    if (m_sketchEditorOpen) {
      leaveOpenSketch(tool);
    }
    start();
  })();
}

void DrawingWorkspace::beforeCommands(const QJsonArray& commands) {
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    if (activeSketch().endedBy(command)) {
      leaveOpenSketch(command.value(QStringLiteral("cmd")).toString());
      return;
    }
  }
}

int DrawingWorkspace::sketchUndoDepth() const { return activeSketch().view > 0 ? undoDepthOf(m_host) : -1; }

void DrawingWorkspace::sketchStepDone(const QString& cmd, int before) {
  // Undo leaves the sketch's own steps where they are: Redo may bring them
  // back.
  if (before < 0 || activeSketch().view <= 0 || cmd == QStringLiteral("undo")) {
    return;
  }
  const int after = undoDepthOf(m_host);
  if (cmd == QStringLiteral("redo")) {
    m_openSketch.stepRedone(before, after);
  } else {
    m_openSketch.stepMade(before, after);
  }
}

QJsonObject DrawingWorkspace::toolCommand(const DrawingToolDef& tool, const ToolPicks& picks,
                                          const QHash<QString, QString>& options) const {
  // The tools' definitions are the program's; the open sketch they edit is
  // this window's (mitcad#6820).
  mitcad::drawings::setActiveSketch(m_openSketch);
  return tool.command(m_drawing, m_sheet, picks, options);
}

void DrawingWorkspace::cancelDrawingSketch() {
  const SketchSession session = activeSketch();
  if (session.view <= 0) {
    return;
  }
  setActiveSketch(SketchSession{});
  // The Design sketch editor ends first (mitcad#5845).
  emit drawingSketchClosed();
  endSketchTool();
  const int depth = undoDepthOf(m_host);
  // Its steps merged into one and taken back: the sketch as it was saved.
  // Kept for Redo, as Cancel Sketch keeps the user's own work.
  if (session.enterDepth >= 0 && depth > session.enterDepth) {
    if (depth > session.enterDepth + 1) {
      run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                      {QStringLiteral("depth"), session.enterDepth},
                      {QStringLiteral("label"), tr("Edit %1").arg(session.name)}});
    }
    run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("undo")}});
  }
  refreshSketchOverlay();
  qDebug().noquote() << QStringLiteral("Drawing sketch cancelled: %1").arg(session.name);
  setStatus(tr("%1 is as it was before it was opened.").arg(session.name), false);
}

void DrawingWorkspace::setSketchHidden(const QString& drawing, int view, int sketch, bool hidden) {
  if (!isOpen() || drawing != m_drawing) {
    return;
  }
  run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_sketch")},
                  {QStringLiteral("drawing"), drawing},
                  {QStringLiteral("view"), view},
                  {QStringLiteral("sketch"), sketch},
                  {QStringLiteral("shown"), !hidden}});
}

bool DrawingWorkspace::isSketchOpen(const QString& drawing, int view, int sketch) const {
  const SketchSession& session = activeSketch();
  return session.view > 0 && session.drawing == drawing && session.view == view && session.sketch == sketch;
}

// --- The editing overlays (mitcad#5832) -------------------------------------

void DrawingWorkspace::setUpSketchOverlay() {
  if (m_sheetView == nullptr) {
    return;
  }
  // Installed after the drafting constraints' hook: asked first, and
  // taking nothing while no sketch is open.
  SketchOverlayHook::Calls calls;
  calls.press = [this](QPointF at) { return sketchOverlayPress(at); };
  calls.move = [this](QPointF at) { return sketchOverlayMove(at); };
  calls.release = [this](QPointF at) { return sketchOverlayRelease(at); };
  calls.doubleClick = [this](QPointF at) { return sketchOverlayDoubleClick(at); };
  calls.key = [this](int key) { return sketchOverlayKey(key); };
  new SketchOverlayHook(m_sheetView, std::move(calls));
}

void DrawingWorkspace::refreshSketchOverlay() {
  const SketchSession session = activeSketch();
  DrawingSketchOverlay overlay;
  if (isOpen() && session.view > 0 && session.drawing == m_drawing) {
    try {
      overlay = parseDrawingSketchOverlay(
          m_host.model().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drawing_sketch")},
                                                 {QStringLiteral("drawing"), session.drawing},
                                                 {QStringLiteral("view"), session.view},
                                                 {QStringLiteral("sketch"), session.sketch}}));
    } catch (const std::exception& e) {
      // Gone (its view deleted, its making undone): nothing to draw.
      qDebug().noquote() << QStringLiteral("Drawing sketch overlay not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  m_sketchOverlay = overlay;
  if (!overlay.present) {
    m_sketchMarkPicked.clear();
    m_sketchMarkHovered.clear();
    m_sketchHandleHovered.clear();
    m_sketchDragged.clear();
    m_sketchDragMoved = false;
  }
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
}

bool DrawingWorkspace::sketchOverlayActive() const {
  // The Design sketch editor takes the sheet's clicks while it is open
  // (mitcad#5845).
  if (!m_sketchOverlay.present || m_modelShown || m_tool != nullptr || m_sheetView == nullptr ||
      m_sketchEditorOpen) {
    return false;
  }
  return sheetOfView(m_answer, activeSketch().view) == m_sheet;
}

void DrawingWorkspace::paintSketchOverlay(QPainter& painter,
                                          const std::function<QPointF(const QPointF&)>& toWidget) const {
  const bool shown = m_sketchOverlay.present && !m_modelShown &&
                     sheetOfView(m_answer, activeSketch().view) == m_sheet;
  if (!shown) {
    m_sketchMarkHits.clear();
    m_sketchHandleHits.clear();
    m_loggedSketchMarks.clear();
    m_loggedSketchOverlay.clear();
    m_loggedSketchPlaces.clear();
    return;
  }
  // The sketch's own colors, on the paper as it is drawn (light, or a dark
  // paper chosen in Preferences).
  const bool dark = draftBackgroundDark(true);
  DrawingSketchLook look;
  look.construction = viewColor(ColorRole::SketchConstruction, dark);
  look.hidden = viewColor(ColorRole::SketchInactive, dark);
  look.projected = viewColor(ColorRole::SketchProjected, dark);
  look.free = viewColor(ColorRole::SketchFree, dark);
  look.handle = viewColor(ColorRole::SketchFree, dark);
  look.handleFill = viewColor(ColorRole::Surface, false);
  look.fixed = viewColor(ColorRole::SketchFixed, dark);
  look.hovered = hoverColor();
  look.dragged = selectionColor();
  const QRectF area(m_sheetView->rect());
  const std::optional<QPointF> draggedAt =
      m_sketchDragged.isEmpty() ? std::nullopt : std::optional<QPointF>(m_sketchDragAt);
  // The curves first, the marks over them, the handles on top.
  DrawingSketchOverlay curves;
  curves.present = true;
  curves.curves = m_sketchOverlay.curves;
  placeDrawingSketchOverlay(&painter, curves, toWidget, area, look, QString(), QString(), std::nullopt);
  if (m_sketchEditorOpen) {
    // The Design sketch editor (mitcad#5845): its constraints, dimensions,
    // previews and highlights over the curves, the points under them; the
    // drawing's own marks and handles take nothing.
    DrawingSketchOverlay points;
    points.present = true;
    points.handles = m_sketchOverlay.handles;
    placeDrawingSketchOverlay(&painter, points, toWidget, area, look, QString(), QString(), std::nullopt);
    m_sketchMarkHits.clear();
    m_sketchHandleHits.clear();
    if (m_sketchEditorPaint) {
      m_sketchEditorPaint(painter);
    }
    return;
  }
  const DraftConstraintPlaced placed =
      placeDraftConstraintMarks(&painter, m_sketchOverlay.marks, toWidget, area,
                                DraftingCanvas::constraintLook(dark), m_sketchMarkPicked, m_sketchMarkHovered, nullptr);
  m_sketchMarkHits = placed.hits;
  DrawingSketchOverlay handles;
  handles.present = true;
  handles.handles = m_sketchOverlay.handles;
  m_sketchHandleHits = placeDrawingSketchOverlay(&painter, handles, toWidget, area, look, m_sketchHandleHovered,
                                                 m_sketchDragged, draggedAt);
  // For the UI tests: what is drawn, and where each mark and point lies
  // in the window.
  if (placed.text != m_loggedSketchMarks) {
    m_loggedSketchMarks = placed.text;
    qDebug().noquote() << QStringLiteral("Drawing sketch marks: %1").arg(placed.text);
  }
  const QString overlayText = drawingSketchOverlayText(m_sketchOverlay);
  if (overlayText != m_loggedSketchOverlay) {
    m_loggedSketchOverlay = overlayText;
    qDebug().noquote() << QStringLiteral("Drawing sketch overlay: %1").arg(overlayText);
  }
  if (!uiPlacesLogged()) {
    return;
  }
  const auto inWindow = [this](const QPointF& p) {
    const QPoint at = m_sheetView->mapTo(m_sheetView->window(), p.toPoint());
    return QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
  };
  QStringList places;
  for (const DraftConstraintHit& hit : placed.hits) {
    places << (hit.dynamic ? QStringLiteral("Drawing sketch dimension %1 at %2").arg(hit.name, inWindow(hit.box.center()))
                           : QStringLiteral("Drawing sketch symbol %1 at %2").arg(hit.kind, inWindow(hit.box.center())));
  }
  for (const DrawingSketchHandleHit& hit : std::as_const(m_sketchHandleHits)) {
    places << QStringLiteral("Drawing sketch point %1 at %2").arg(hit.id, inWindow(hit.box.center()));
  }
  const QString joined = places.join(QLatin1Char('\n'));
  if (joined != m_loggedSketchPlaces) {
    m_loggedSketchPlaces = joined;
    for (const QString& line : std::as_const(places)) {
      qDebug().noquote() << line;
    }
  }
}

bool DrawingWorkspace::sketchOverlayPress(QPointF at) {
  if (!sketchOverlayActive()) {
    return false;
  }
  if (const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_sketchMarkHits, at)) {
    m_sketchMarkPicked = hit->constraint;
    qDebug().noquote() << QStringLiteral("Drawing sketch mark picked: %1 %2").arg(hit->kind, hit->constraint);
    m_sheetView->setFocus(Qt::MouseFocusReason);
    m_sheetView->update();
    return true;
  }
  if (!m_sketchMarkPicked.isEmpty()) {
    m_sketchMarkPicked.clear();
    m_sheetView->update();
  }
  const std::optional<DrawingSketchHandleHit> handle = drawingSketchHandleAt(m_sketchHandleHits, at);
  if (!handle) {
    return false;
  }
  if (handle->fixed) {
    setStatus(tr("A projected point follows its edge in the view: it cannot be dragged."), true);
    return true;
  }
  m_sketchDragged = handle->id;
  m_sketchDragAt = at;
  m_sketchDragMoved = false;
  // Where the drag's edits begin (mitcad#5837): the release makes them one
  // undo step.
  m_sketchDragDepth = undoDepthOf(m_host);
  m_sketchDragSent = at;
  m_sketchDragSteps = 0;
  m_sheetView->setFocus(Qt::MouseFocusReason);
  m_sheetView->update();
  return true;
}

void DrawingWorkspace::dragSketchPointTo(QPointF at) {
  // The point where the pointer is now, the sketch solved from there
  // (mitcad#5837): it follows the pointer as a design sketch's point does.
  const QString point = m_sketchDragged;
  const QPointF to = m_sheetView->toSheet(at);
  m_sketchDragSent = at;
  qDebug().noquote()
      << QStringLiteral("Drawing sketch point follows: %1 to %2,%3").arg(point).arg(to.x(), 0, 'f', 3).arg(to.y(), 0, 'f', 3);
  if (editOpenSketch(QJsonArray{QJsonObject{{QStringLiteral("op"), QStringLiteral("move")},
                                            {QStringLiteral("point"), point},
                                            {QStringLiteral("to"), QJsonArray{to.x(), to.y()}}}})) {
    ++m_sketchDragSteps;
  }
  // The edit read the overlay again: the drag goes on with this point
  // while the sketch is still there.
  if (m_sketchOverlay.present) {
    m_sketchDragged = point;
  }
}

void DrawingWorkspace::endSketchDrag(bool keep) {
  const int start = m_sketchDragDepth;
  const int steps = m_sketchDragSteps;
  m_sketchDragged.clear();
  m_sketchDragMoved = false;
  m_sketchDragDepth = -1;
  m_sketchDragSteps = 0;
  const int depth = undoDepthOf(m_host);
  if (start >= 0 && steps > 0 && depth > start) {
    // The drag's edits as one undo step, or (Esc) taken back.
    if (depth > start + 1) {
      run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                      {QStringLiteral("depth"), start},
                      {QStringLiteral("label"), tr("Drag in %1").arg(activeSketch().name)}});
    }
    if (!keep) {
      run(UndoSteps::dropCommand());
    }
  }
  refreshSketchOverlay();
}

bool DrawingWorkspace::sketchOverlayMove(QPointF at) {
  if (!m_sketchDragged.isEmpty()) {
    m_sketchDragAt = at;
    m_sketchDragMoved = true;
    // Live (mitcad#5837): a move of half a pixel or more is sent.
    const QPointF moved = at - m_sketchDragSent;
    if (std::abs(moved.x()) >= 0.5 || std::abs(moved.y()) >= 0.5) {
      dragSketchPointTo(at);
    }
    m_sheetView->update();
    return true;
  }
  if (!sketchOverlayActive()) {
    return false;
  }
  const std::optional<DraftConstraintHit> mark = draftConstraintHitAt(m_sketchMarkHits, at);
  const QString hoveredMark = mark ? mark->constraint : QString();
  const std::optional<DrawingSketchHandleHit> handle =
      mark ? std::nullopt : drawingSketchHandleAt(m_sketchHandleHits, at);
  const QString hoveredHandle = handle ? handle->id : QString();
  if (hoveredMark != m_sketchMarkHovered || hoveredHandle != m_sketchHandleHovered) {
    m_sketchMarkHovered = hoveredMark;
    m_sketchHandleHovered = hoveredHandle;
    m_sheetView->update();
  }
  return false;
}

bool DrawingWorkspace::sketchOverlayRelease(QPointF at) {
  if (m_sketchDragged.isEmpty()) {
    return false;
  }
  const QString point = m_sketchDragged;
  const bool moved = m_sketchDragMoved;
  m_sheetView->update();
  if (!moved) {
    endSketchDrag(true);
    return true;
  }
  // Dropped where the pointer is: the sketch solved from there, the last
  // live edit's place unless the pointer moved on since.
  const QPointF to = m_sheetView->toSheet(at);
  qDebug().noquote()
      << QStringLiteral("Drawing sketch point dragged: %1 to %2,%3").arg(point).arg(to.x(), 0, 'f', 3).arg(to.y(), 0, 'f', 3);
  if (m_sketchDragSteps == 0 || at != m_sketchDragSent) {
    dragSketchPointTo(at);
  }
  endSketchDrag(true);
  return true;
}

bool DrawingWorkspace::sketchOverlayDoubleClick(QPointF at) {
  if (!sketchOverlayActive()) {
    return false;
  }
  const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_sketchMarkHits, at);
  if (!hit || !hit->dynamic) {
    return false;
  }
  if (m_sketchOverlay.driven.contains(hit->constraint)) {
    setStatus(tr("This dimension is driven: it shows what the sketch measures and takes no value."), true);
    return true;
  }
  const QString dimension = hit->constraint;
  qDebug().noquote() << QStringLiteral("Drawing sketch dimension editor opened: %1").arg(dimension);
  DraftingCanvas::openConstraintEditor(m_sheetView, *hit, [this, dimension](const QString& value) {
    m_sheetView->setFocus(Qt::OtherFocusReason);
    editOpenSketch(QJsonArray{QJsonObject{{QStringLiteral("op"), QStringLiteral("set_value")},
                                          {QStringLiteral("dimension"), dimension},
                                          {QStringLiteral("value"), value}}});
  });
  return true;
}

bool DrawingWorkspace::sketchOverlayKey(int key) {
  if (m_sketchEditorOpen) {
    return false; // the Design sketch editor's keys (mitcad#5845)
  }
  if (!m_sketchDragged.isEmpty() && key == Qt::Key_Escape) {
    // The drag let go: the point back where it was, its live edits taken
    // back (mitcad#5837).
    qDebug().noquote() << QStringLiteral("Drawing sketch drag cancelled: %1").arg(m_sketchDragged);
    endSketchDrag(false);
    m_sheetView->update();
    return true;
  }
  if (m_sketchMarkPicked.isEmpty() || !m_sketchOverlay.present) {
    return false;
  }
  if (key == Qt::Key_Delete || key == Qt::Key_Backspace) {
    const QString item = m_sketchMarkPicked;
    m_sketchMarkPicked.clear();
    editOpenSketch(QJsonArray{QJsonObject{{QStringLiteral("op"), QStringLiteral("delete")},
                                          {QStringLiteral("items"), QJsonArray{item}}}});
    return true;
  }
  if (key == Qt::Key_Escape) {
    m_sketchMarkPicked.clear();
    m_sheetView->update();
    return true;
  }
  return false;
}

bool DrawingWorkspace::editOpenSketch(const QJsonArray& edits) {
  const SketchSession session = activeSketch();
  if (!isOpen() || session.view <= 0 || session.drawing != m_drawing) {
    return false;
  }
  const bool done = run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_sketch")},
                                    {QStringLiteral("drawing"), session.drawing},
                                    {QStringLiteral("view"), session.view},
                                    {QStringLiteral("sketch"), session.sketch},
                                    {QStringLiteral("edits"), edits}});
  // As the model has it now (a refusal changes nothing).
  refreshSketchOverlay();
  return done;
}

} // namespace mitcad::drawings
